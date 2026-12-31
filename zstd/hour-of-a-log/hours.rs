//! A compressed log where any hour is found without opening the rest.
//!
//! Each entry starts with its date and its time, `2026-12-26T14:05:09Z …`. What follows without a date, the lines of a stack trace for
//! example, belongs to the entry before.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeSet, VecDeque};
use std::io::{self, BufRead, Read, Seek, Write};
use std::ops::RangeInclusive;
use std::thread::available_parallelism;

use bitcoin2050_zstd::seekable::{LARGEST_FRAME_CONTENT_BYTES, Reader, Writer};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};

/// A part opens alone. With shorter ones the hour is found sooner; with longer ones the file is smaller.
const LINES_PER_PART: u64 = 2_000;
const BYTES_PER_PART: u64 = 1 << 20;
/// How many lines late a line may come: `pack` refuses the others, and `lines_between` looks that far.
const MOST_LATE: u64 = 2_000;
/// Longer than any line, so that a part never ends in the middle of one.
const MAX_PART_BYTES: u64 = 64 << 20;
/// How many lines are read ahead, to know whether the clock of the present one is right. The first `MOST_LATE` say nothing: they may be late.
const LINES_AHEAD: usize = 4_000;
/// With very long lines, there are fewer.
const MOST_BYTES_AHEAD: usize = 64 << 20;
/// Of those, the ones that are asked first, at no regular distance: a clock may be wrong every hour.
const WITNESSES: [usize; 5] = [MOST_LATE as usize, 2_477, 2_986, 3_491, 3_999];

/// What `pack` has to say about a log.
#[derive(Default)]
pub struct Packed {
    pub lines: u64,
    /// The number and the date of the lines that go with the line before them, because their own date is of another time.
    pub ahead: Vec<(u64, String)>,
}

/// Writes the log in parts, that all the processors compress. The file is the same whatever their number.
pub fn pack<Output: Write>(log: impl BufRead, output: Output) -> io::Result<(Output, Packed)> {
    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    let threads = CompressionParameter::Threads(available_parallelism().ok());
    parameters.set(threads).map_err(io::Error::other)?;
    let mut output = Writer::with_parameters(output, &parameters, LARGEST_FRAME_CONTENT_BYTES)
        .map_err(io::Error::other)?;
    let mut log = Waiting { log, lines: VecDeque::new(), bytes: 0 };
    let (mut order, mut packed) = (Order::default(), Packed::default());
    let (mut part_lines, mut part_start) = (0, 0);
    let mut ahead_in_part = Vec::new();
    while let Some(line) = log.next_line()? {
        packed.lines += 1;
        let number = packed.lines;
        let in_line = |reason: &str| io::Error::other(format!("line {number} {reason}"));
        if number == 1 && line.time().is_none() {
            return Err(in_line("has no date, such as 2026-12-26T14:05:09Z"));
        }
        // From here on, a line whose clock was wrong is one without a date.
        let is_ahead = line.time().is_some_and(|time| log.is_ahead(time));
        let time = line.time().filter(|_| !is_ahead);

        let part_bytes = output.position() - part_start;
        let is_full = part_lines >= LINES_PER_PART || part_bytes >= BYTES_PER_PART;
        if is_full && time.is_some_and(|time| time >= order.latest.as_slice()) {
            output.end_frame()?;
            (part_lines, part_start) = (0, output.position());
            packed.ahead.append(&mut ahead_in_part);
        }
        if is_ahead {
            let says = String::from_utf8_lossy(line.time().unwrap_or_default());
            ahead_in_part.push((number, says.into_owned()));
        }
        order.add(time, number, part_lines == 0).map_err(|reason| in_line(&reason))?;
        if part_bytes + line.bytes.len() as u64 > MAX_PART_BYTES {
            return Err(in_line("has no date, nor do the 64 MB before it"));
        }
        output.write_all(&line.bytes)?;
        part_lines += 1;
    }
    // Those of the last part have no other one after them to tell them by: `lines_between` finds them at the time that they say.
    Ok((output.finish()?, packed)) // writes the table that says where each part is
}

struct Line {
    bytes: Vec<u8>,
    /// Where the time that it starts with ends.
    end_of_time: Option<usize>,
}

impl Line {
    fn time(&self) -> Option<&[u8]> {
        self.end_of_time.map(|end| &self.bytes[..end])
    }
}

/// The lines that were read, and are not written yet: they know more about the first of them.
struct Waiting<Log> {
    log: Log,
    lines: VecDeque<Line>,
    bytes: usize,
}

impl<Log: BufRead> Waiting<Log> {
    fn next_line(&mut self) -> io::Result<Option<Line>> {
        while self.lines.len() <= LINES_AHEAD && self.bytes < MOST_BYTES_AHEAD {
            let mut bytes = Vec::new();
            if self.log.by_ref().take(MAX_PART_BYTES).read_until(b'\n', &mut bytes)? == 0 {
                break;
            }
            self.bytes += bytes.len();
            let end_of_time = time_of(&bytes).map(<[u8]>::len);
            self.lines.push_back(Line { bytes, end_of_time });
        }
        let line = self.lines.pop_front();
        self.bytes -= line.as_ref().map_or(0, |line| line.bytes.len());
        Ok(line)
    }

    /// A clock that was wrong for a moment says 2099, and most of the lines that come well after it are of an earlier time.
    fn is_ahead(&self, time: &[u8]) -> bool {
        let is_doubtful = |place: &usize| {
            let first = self.lines.iter().skip(*place).find_map(Line::time);
            first.is_some_and(|after| after < time)
        };
        // In a log that is in order, this is all there is to do.
        if !WITNESSES.iter().any(is_doubtful) {
            return false;
        }
        let mut votes = 0;
        for after in self.lines.iter().skip(WITNESSES[0]).filter_map(Line::time) {
            votes += if after < time { 1 } else { -1 };
        }
        votes > 0
    }
}

/// Servers write a few lines out of order. A part starts with the latest time so far, and no line comes in a part that starts `MOST_LATE` lines after
/// a later time: `lines_between` counts on both.
#[derive(Default)]
struct Order {
    latest: Vec<u8>,
    /// The parts that a late line may still come after, and the one before them: the number and the time of their first lines.
    parts: VecDeque<(u64, Vec<u8>)>,
}

impl Order {
    /// `time` is that of the line, if it says one that is right.
    fn add(&mut self, time: Option<&[u8]>, number: u64, starts_a_part: bool) -> Result<(), String> {
        if starts_a_part {
            // Only the first line of the log may start a part without a time that is right. Then nothing is too late for it.
            self.parts.push_back((number, time.unwrap_or_default().to_vec()));
            while self.parts.get(1).is_some_and(|(start, _)| start + MOST_LATE <= number) {
                self.parts.pop_front();
            }
        }
        let Some(time) = time else { return Ok(()) };
        let is_too_late = match (self.parts.front(), self.parts.back()) {
            (Some((start, earliest)), Some((present, _))) => {
                start + MOST_LATE <= *present && time < earliest.as_slice()
            }
            _ => false,
        };
        if is_too_late {
            let (time, latest) =
                (String::from_utf8_lossy(time), String::from_utf8_lossy(&self.latest));
            return Err(format!("goes back in time, to {time} after {latest}: sort the log first"));
        }
        if time > self.latest.as_slice() {
            self.latest = time.to_vec();
        }
        Ok(())
    }
}

/// `2026-12-26T14:05:09Z`, or `2026-12-26 14:05:09`, for a line that starts so.
pub fn time_of(line: &[u8]) -> Option<&[u8]> {
    const DAY: &[u8] = b"0000-00-00";
    const HOUR_AFTER_A_SPACE: &[u8] = b" 00:00";
    let after_day = line.get(DAY.len()..)?;
    if !starts_like(line, DAY) {
        return None;
    }
    let is_in_two_words = starts_like(after_day, HOUR_AFTER_A_SPACE);
    let second_word = DAY.len() + usize::from(is_in_two_words);
    let end = line[second_word..].iter().position(u8::is_ascii_whitespace);
    Some(&line[..end.map_or(line.len(), |end| second_word + end)])
}

/// A `0` in the model stands for any digit.
fn starts_like(text: &[u8], model: &[u8]) -> bool {
    let is_like = |(byte, model): (&u8, &u8)| match model {
        b'0' => byte.is_ascii_digit(),
        separator => byte == separator,
    };
    text.len() >= model.len() && text.iter().zip(model).all(is_like)
}

/// Whether this is the start of a time, written as `model` is, down to the end of one of its parts: `2026-07`, or `2026-07-14T10`. With `2026-7`, that
/// comes after all the months of the year, the answer would be empty, and nobody would know why.
fn is_start_of_a_time(text: &[u8], model: &[u8]) -> bool {
    const MONTH: (usize, RangeInclusive<u8>) = (5, 1..=12);
    const DAY: (usize, RangeInclusive<u8>) = (8, 1..=31);
    const HOUR: (usize, RangeInclusive<u8>) = (11, 0..=24);
    let is_like = |(byte, model): (&u8, &u8)| {
        if model.is_ascii_digit() { byte.is_ascii_digit() } else { byte == model }
    };
    let ends_a_part = !model.get(text.len()).is_some_and(u8::is_ascii_digit);
    let exists = |(place, range): (usize, RangeInclusive<u8>)| {
        let digits = text.get(place..place + 2).and_then(|digits| str::from_utf8(digits).ok());
        digits.and_then(|digits| digits.parse().ok()).is_none_or(|number| range.contains(&number))
    };
    let is_written_alike = text.len() <= model.len() && text.iter().zip(model).all(is_like);
    is_written_alike && ends_a_part && [MONTH, DAY, HOUR].into_iter().all(exists)
}

fn check_times(from: &[u8], to: &[u8], model: &[u8]) -> Result<(), String> {
    const MONTH_BYTES: usize = 7;
    let text = String::from_utf8_lossy;
    for time in [from, to] {
        if !is_start_of_a_time(time, model) {
            let (time, model) = (text(time), text(model));
            let start = &model[..MONTH_BYTES];
            return Err(format!(
                "{time}: write it as this log does, {model}, or its start, as {start}"
            ));
        }
    }
    if from >= to {
        return Err(format!(
            "{} is not after {}: give the start, then the end",
            text(to),
            text(from)
        ));
    }
    Ok(())
}

pub struct PackedLog<File> {
    reader: Reader<File>,
    /// The others were not even read.
    opened: BTreeSet<usize>,
}

impl<File: Read + Seek> PackedLog<File> {
    pub fn open(file: File) -> io::Result<Self> {
        Ok(Self { reader: Reader::new(file)?, opened: BTreeSet::new() })
    }

    pub fn part_count(&self) -> usize {
        self.reader.table().frame_count()
    }

    pub fn opened_count(&self) -> usize {
        self.opened.len()
    }

    /// Calls `found` with each line whose time is at `from` or after it, and before `to`. Each is the start of a time, as short as you like, written as
    /// those of the log.
    pub fn lines_between(
        &mut self,
        from: &[u8],
        to: &[u8],
        mut found: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.part_count() == 0 {
            return Ok(());
        }
        let first_time = time_of(self.part(0)?).unwrap_or_default().to_vec();
        check_times(from, to, &first_time).map_err(io::Error::other)?;
        // The part before may end with lines of the hour.
        let first = self.first_part_starting_at(from)? - 1;
        let mut part = self.part(first)?.to_vec();
        let mut lines_after = 0;
        for next in first + 1..=self.part_count() {
            let next_part =
                if next < self.part_count() { self.part(next)?.to_vec() } else { Vec::new() };
            let next_start = time_of(&next_part);
            // A part starts with the latest time so far. A line that says a later one had a clock that was wrong: it goes with the line before it.
            let time_in_order =
                |line| time_of(line).filter(|time| next_start.is_none_or(|next| *time <= next));
            let is_in = |time: &[u8]| from <= time && time < to;

            let mut lines = part.split_inclusive(|byte| *byte == b'\n');
            // The lines before the first right time go with it, and a clock may be wrong for the whole of the first part.
            let first_right = lines.clone().find_map(time_in_order).or(next_start);
            let mut is_wanted = first_right.is_some_and(is_in);
            lines.try_for_each(|line| {
                is_wanted = time_in_order(line).map_or(is_wanted, is_in);
                if is_wanted { found(line) } else { Ok(()) }
            })?;

            // The first part may start with a clock that is wrong.
            let is_after = next > 1 && time_of(&part).is_some_and(|start| start >= to);
            if is_after {
                lines_after += part.split_inclusive(|byte| *byte == b'\n').count() as u64;
            }
            if lines_after >= MOST_LATE {
                break; // no line comes later than that
            }
            part = next_part;
        }
        Ok(())
    }

    /// Cuts the file in two again and again: 20 parts are enough to find one among a million. The first part is before them all, whatever it says.
    fn first_part_starting_at(&mut self, time: &[u8]) -> io::Result<usize> {
        let (mut low, mut high) = (1, self.part_count());
        while low < high {
            let middle = usize::midpoint(low, high);
            if self.part(middle)? < time {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        Ok(low)
    }

    /// In a file that another program has cut anywhere, the search would lead to the wrong lines.
    fn part(&mut self, index: usize) -> io::Result<&[u8]> {
        self.opened.insert(index);
        let part = self.reader.frame_content(index)?;
        if time_of(part).is_none() {
            return Err(io::Error::other("a part does not start with a date: `pack` makes ours"));
        }
        Ok(part)
    }
}
