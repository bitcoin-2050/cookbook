//! What the server does: it finds the false readings, those that come twice and those that never came, without any secret.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, BufReader, Read};
use std::num::NonZero;
use std::ops::Range;
use std::thread;

use bitcoin2050_p521_schnorr::{BatchError, BatchItem, PublicKey, WeightSourceError, verify_batch};

use crate::keys::from_digits;
use crate::sensor::{MOST_LINE_BYTES, signed_bytes};

/// What is read at once, at most: some thousands of lines. Checked together, each takes less time.
const BYTES_AT_ONCE: usize = 1 << 21;
/// Fewer lines than that are not worth one more thread.
const LINES_FOR_A_THREAD: usize = 256;
const NOT_SIGNED: &str = "this is not a signed reading";
const ENDS_AS_ON_WINDOWS: &str =
    "this line ends as on Windows: check the file as the sensor made it";

/// What came from each sensor. Keep it from one check to the next.
pub type LastNumbers = BTreeMap<u32, Came>;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Came {
    pub last: u64,
    /// The holes before it, the first number of each with its last: the readings that have not come, and still may. They are all kept: a hole
    /// takes some bytes, and the signed line that makes one takes 270.
    pub holes: BTreeMap<u64, u64>,
}

/// What `check` tells of a line.
pub enum Line<'line> {
    /// Its signature is good, and it never came before: keep it.
    Good(Reading<'line>),
    /// And why.
    Refused(&'line str),
}

pub struct Reading<'line> {
    pub sensor: u32,
    pub number: u64,
    pub measured: &'line [u8],
    /// It comes after one that the sensor made later. Do not take it for the present: somebody may have kept it back.
    pub is_late: bool,
    /// As it came, without its end: whoever has it can check it again.
    pub line: &'line [u8],
}

/// A line that is written as a sensor writes one. Its signature is good once `refuse_the_false` has left it there.
pub struct SignedLine {
    pub line: Vec<u8>,
    pub sensor: u32,
    pub number: u64,
    /// The place of the reading in the line.
    measured: Range<usize>,
    public_key: PublicKey,
    signed: Vec<u8>,
    signature: Vec<u8>,
}

impl SignedLine {
    pub fn reading(&self, place: Place) -> Reading<'_> {
        let measured = &self.line[self.measured.clone()];
        let is_late = place == Place::Late;
        Reading { sensor: self.sensor, number: self.number, measured, is_late, line: &self.line }
    }
}

/// Where a reading comes among those of its sensor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    AfterTheOthers,
    /// In a hole: the sensor made later ones, and they came before it.
    Late,
}

/// Checks a file, or what comes over one connection, and tells each line to `tell`, in their order, as soon as it is there.
///
/// A reading has come once `tell` has taken it. If `tell` gives an error, or if the connection is cut, everything told before counts, and nothing
/// else does: the sensor sends the rest again.
pub fn check(
    source: impl Read,
    keys: &HashMap<u32, PublicKey>,
    last_numbers: &mut LastNumbers,
    mut tell: impl FnMut(Line<'_>) -> io::Result<()>,
) -> io::Result<()> {
    let mut source = BufReader::with_capacity(BYTES_AT_ONCE, source);
    loop {
        let mut lines = read_what_is_there(&mut source, keys)?;
        if lines.is_empty() {
            return Ok(());
        }
        refuse_the_false(&mut lines)?;
        for line in &lines {
            match line {
                Ok(good) => tell_once(good, last_numbers, &mut tell)?,
                Err(why) => tell(Line::Refused(why))?,
            }
        }
    }
}

/// Waits for one line, and takes those that came with it. Nothing at the end.
pub fn read_what_is_there(
    source: &mut BufReader<impl Read>,
    keys: &HashMap<u32, PublicKey>,
) -> io::Result<Vec<Result<SignedLine, String>>> {
    let mut lines = Vec::new();
    loop {
        let mut line = Vec::new();
        // Somebody who sends a line without an end does not fill the memory.
        source.by_ref().take(MOST_LINE_BYTES as u64).read_until(b'\n', &mut line)?;
        let has_an_end = line.pop_if(|byte| *byte == b'\n').is_some();
        if !has_an_end && line.len() == MOST_LINE_BYTES {
            source.skip_until(b'\n')?;
            lines.push(Err(format!("a line has {MOST_LINE_BYTES} bytes at most")));
        } else if has_an_end || !line.is_empty() {
            lines.push(read_line(line, keys));
        }
        // The next one may take an hour: these do not wait for it.
        if !source.buffer().contains(&b'\n') {
            return Ok(lines);
        }
    }
}

/// The number is believed now, and not before: the signature covers it.
fn tell_once(
    good: &SignedLine,
    last_numbers: &mut LastNumbers,
    tell: &mut impl FnMut(Line<'_>) -> io::Result<()>,
) -> io::Result<()> {
    let came = last_numbers.entry(good.sensor).or_default();
    match came.place_of(good.sensor, good.number) {
        Ok(place) => tell(Line::Good(good.reading(place)))?,
        Err(why) => return tell(Line::Refused(&why)),
    }
    came.add(good.number);
    Ok(())
}

/// A line for each sensor: its number, the last number that came, and the holes before it, `7 2501 4-4 10-12`.
pub fn to_lines(last_numbers: &LastNumbers) -> String {
    let lines = last_numbers.iter().map(|(sensor, Came { last, holes })| {
        let holes = holes.iter().map(|(first, last)| format!(" {first}-{last}"));
        format!("{sensor} {last}{}\n", holes.collect::<String>())
    });
    lines.collect()
}

/// Nothing if one of the lines is not one of them.
pub fn from_lines(lines: &str) -> Option<LastNumbers> {
    let numbers = lines.lines().map(|line| {
        let mut words = line.split(' ');
        let (sensor, last) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
        let holes = words.map(|hole| {
            let (first, last) = hole.split_once('-')?;
            Some((first.parse().ok()?, last.parse().ok()?))
        });
        Some((sensor, Came { last, holes: holes.collect::<Option<_>>()? }))
    });
    numbers.collect()
}

impl Came {
    /// Where this number comes, or why it is refused.
    pub fn place_of(&self, sensor: u32, number: u64) -> Result<Place, String> {
        if number > self.last {
            return Ok(Place::AfterTheOthers);
        }
        let is_missing = self.hole_of(number).is_some();
        let why = || format!("number {number} of sensor {sensor} came already");
        is_missing.then_some(Place::Late).ok_or_else(why)
    }

    /// The first number and the last of the hole where this number is.
    fn hole_of(&self, number: u64) -> Option<(u64, u64)> {
        let (first, last) = self.holes.range(..=number).next_back()?;
        (number <= *last).then_some((*first, *last))
    }

    pub fn add(&mut self, number: u64) {
        if number > self.last {
            if number > self.last + 1 {
                self.holes.insert(self.last + 1, number - 1);
            }
            self.last = number;
        } else if let Some((first, last)) = self.hole_of(number) {
            self.holes.remove(&first);
            if first < number {
                self.holes.insert(first, number - 1);
            }
            if number < last {
                self.holes.insert(number + 1, last);
            }
        }
    }
}

/// A line that says the same thing with other bytes, `007` for `7` or a space at the end, is not the one that the sensor sent.
fn read_line(line: Vec<u8>, keys: &HashMap<u32, PublicKey>) -> Result<SignedLine, String> {
    let read = || {
        let mut parts = line.splitn(3, |byte| *byte == b' ');
        let sensor: u32 = str::from_utf8(parts.next()?).ok()?.parse().ok()?;
        let number: u64 = str::from_utf8(parts.next()?).ok()?.parse().ok()?;
        let start = format!("{sensor} {number} ");
        let rest = line.strip_prefix(start.as_bytes())?;
        let space = rest.iter().rposition(|byte| *byte == b' ')?;
        let signature = from_digits(str::from_utf8(&rest[space + 1..]).ok()?)?;
        Some((sensor, number, start.len()..start.len() + space, signature))
    };
    let why_not = if line.ends_with(b"\r") { ENDS_AS_ON_WINDOWS } else { NOT_SIGNED };
    let (sensor, number, measured, signature) = read().ok_or(why_not)?;
    let public_key = *keys.get(&sensor).ok_or("this sensor is not in the list")?;
    let signed = signed_bytes(sensor, number, &line[measured.clone()]);
    Ok(SignedLine { line, sensor, number, measured, public_key, signed, signature })
}

/// The cores of the computer share the lines.
pub fn refuse_the_false(lines: &mut [Result<SignedLine, String>]) -> io::Result<()> {
    if lines.len() <= LINES_FOR_A_THREAD {
        return refuse_the_false_of_a_part(lines);
    }
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let part = lines.len().div_ceil(cores).max(LINES_FOR_A_THREAD);
    thread::scope(|scope| {
        let mut checks = Vec::new();
        for part in lines.chunks_mut(part) {
            let check = || refuse_the_false_of_a_part(part);
            checks.push(thread::Builder::new().spawn_scoped(scope, check)?);
        }
        let stopped = |_| Err(io::Error::other("a thread that checked lines has stopped"));
        checks.into_iter().try_for_each(|check| check.join().unwrap_or_else(stopped))
    })
}

/// A batch says whether all are good, faster than one after the other. When it is not, each line is checked alone.
fn refuse_the_false_of_a_part(lines: &mut [Result<SignedLine, String>]) -> io::Result<()> {
    let items: Vec<BatchItem<'_>> = lines
        .iter()
        .flatten()
        .map(|line| BatchItem {
            public_key: &line.public_key,
            message: &line.signed,
            signature: &line.signature,
        })
        .collect();
    // These bytes must come from the system: with others that can be guessed, false lines could pass together.
    let verdict =
        verify_batch(&items, |weight| getrandom::fill(weight).map_err(|_| WeightSourceError));
    match verdict {
        Ok(()) | Err(BatchError::Empty) => Ok(()),
        Err(BatchError::InvalidSignature { .. }) => {
            for line in lines {
                let Ok(read) = line else { continue };
                if let Err(error) = read.public_key.verify(&read.signed, &read.signature) {
                    *line = Err(error.to_string());
                }
            }
            Ok(())
        }
        Err(error) => Err(io::Error::other(error)),
    }
}
