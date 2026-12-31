//! A year of an account in a small file, given back letter for letter. A line that does not add up is refused before it is put away.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use bitcoin2050_compact_encoding::{
    StreamCursor, open_container, write_container, write_leb128, zigzag,
};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::clock::{SECONDS_IN_A_DAY, seconds_of, written_day};

/// The first byte of the file, once it is open. Change it when the format does.
const VERSION: u8 = 1;
/// It is written once and kept for ten years: the time that a small size takes is well spent.
const LEVEL: i32 = 19;
/// A million lines. A file that says that it holds more is damaged, or was made to fill your memory.
const MOST_OPEN_BYTES: u64 = 64 << 20;
const WINDOWS_LINE_END: &str = "\r\n";
const CENTS: u64 = 100;
/// The last day of the year 9999: a year has four digits here.
const LAST_DAY: u64 = 2_932_896;

/// How a bank writes its table: `2027-01-04,RENT,-845.00,995.22`, or `2027-01-04;RENT;-845,00;995,22` where the comma is for the cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Points,
    Commas,
}

impl Style {
    fn separator(self) -> char {
        match self {
            Self::Points => ',',
            Self::Commas => ';',
        }
    }

    fn cents_mark(self) -> char {
        match self {
            Self::Points => '.',
            Self::Commas => ',',
        }
    }

    /// `-845.00`. Written with whole numbers: a fraction in base two has no exact cent.
    fn written(self, cents: i64) -> String {
        let (sign, size) = (if cents < 0 { "-" } else { "" }, cents.unsigned_abs());
        format!("{sign}{}{}{:02}", size / CENTS, self.cents_mark(), size % CENTS)
    }

    fn cents_of(self, text: &str) -> Result<i64, String> {
        let cents = text.split_once(self.cents_mark()).and_then(|(whole, cents)| {
            format!("{whole}{cents}").parse::<i64>().ok().filter(|_| cents.len() == 2)
        });
        // `+5.00`, `05.00` and `-0.00` would come back in another form.
        let cents = cents.filter(|cents| self.written(*cents) == text);
        cents.ok_or_else(|| format!("`{text}`: an amount is written {}", self.written(-84_500)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Since 1970.
    pub day: u64,
    /// As the bank wrote it, whatever it holds.
    pub label: String,
    pub cents: i64,
    /// What is on the account after this line.
    pub balance: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Statement {
    style: Style,
    /// `\n`, or `\r\n` for a table that Windows wrote.
    has_windows_ends: bool,
    /// The first line of the table, in the words of the bank.
    titles: String,
    /// What was on the account before the first line.
    pub opening: i64,
    pub lines: Vec<Line>,
}

impl Statement {
    /// Reads the table of a bank, and refuses one that does not add up or that could not be given back as it is.
    pub fn read(table: &str) -> Result<Self, String> {
        let has_windows_ends = table.contains(WINDOWS_LINE_END);
        let end = if has_windows_ends { WINDOWS_LINE_END } else { "\n" };
        let whole = table.strip_suffix(end).ok_or("the last line has no end: the file is cut")?;
        let mut lines = (1..).zip(whole.split(end));
        let titles = lines.next().map_or("", |(_, titles)| titles);
        let cells = |style: Style| titles.split(style.separator()).count();
        let style = [Style::Points, Style::Commas].into_iter().find(|style| cells(*style) == 4);
        let style =
            style.ok_or("line 1: four titles are expected: date, label, amount, balance")?;
        let mut statement =
            Self { style, has_windows_ends, titles: titles.to_owned(), opening: 0, lines: vec![] };
        for (number, text) in lines {
            let line = read_line(style, text).map_err(|why| format!("line {number}: {why}"))?;
            statement.add(line).map_err(|why| format!("line {number}: {why}"))?;
        }
        if statement.lines.is_empty() {
            return Err("line 2: there is no line under the titles".to_owned());
        }
        Ok(statement)
    }

    fn add(&mut self, line: Line) -> Result<(), String> {
        let before = match self.lines.last() {
            Some(last) if last.day > line.day => {
                return Err(format!("{} comes after {}", day_text(line.day), day_text(last.day)));
            }
            Some(last) => last.balance,
            None => {
                let opening = line.balance.checked_sub(line.cents);
                self.opening = opening.ok_or("the balance is out of reach")?;
                self.opening
            }
        };
        if before.checked_add(line.cents) != Some(line.balance) {
            let [before, cents, balance] =
                [before, line.cents, line.balance].map(|cents| self.style.written(cents));
            return Err(format!("{before} and {cents} do not make {balance}"));
        }
        self.lines.push(line);
        Ok(())
    }

    /// The small file. The balances are not in it, but for the first one: the amounts give them back.
    pub fn pack(&self) -> Result<Vec<u8>, String> {
        let level = CompressionLevel::new(LEVEL).map_err(|error| error.to_string())?;
        let mut labels = Labels::default();
        let [mut days, mut which, mut amounts] = [const { Vec::new() }; 3];
        let mut day_before = 0;
        for line in &self.lines {
            write_leb128(&mut days, line.day - day_before); // the days only go forward
            write_leb128(&mut which, labels.number_of(&line.label));
            write_leb128(&mut amounts, zigzag(line.cents));
            day_before = line.day;
        }
        let mut head = vec![u8::from(self.style == Style::Commas), u8::from(self.has_windows_ends)];
        write_leb128(&mut head, zigzag(self.opening));
        write_leb128(&mut head, self.lines.len() as u64);
        write_text(&mut head, &self.titles);
        let streams: [&[u8]; 5] = [&head, &labels.texts, &days, &which, &amounts];
        Ok(compress(&write_container(VERSION, &streams), &EncoderOptions::new(level)))
    }

    /// Reads what `pack` made. A damaged file is refused, and one that lies about its size takes no memory.
    pub fn unpack(packed: &[u8]) -> Result<Self, Box<dyn Error>> {
        let open = decompress(packed, &DecoderLimits::for_output(MOST_OPEN_BYTES), None);
        let open = open.map_err(|error| format!("damaged, or no file of ours: {error}"))?;
        let [head, labels, days, which, amounts] = open_container(&open, VERSION)?;
        let mut head = StreamCursor::new("head", head);
        let [is_commas, has_windows_ends] = [read_flag(&mut head)?, read_flag(&mut head)?];
        let opening = head.read_zigzag()?;
        let count = head.read_leb128_usize()?;
        let titles = read_text(&mut head)?;
        head.expect_end()?;
        let labels = read_labels(labels)?;

        let style = if is_commas { Style::Commas } else { Style::Points };
        let [mut days, mut which, mut amounts] =
            [("days", days), ("labels", which), ("amounts", amounts)]
                .map(|(name, bytes)| StreamCursor::new(name, bytes));
        let mut lines: Vec<Line> = Vec::new();
        let (mut day, mut balance) = (0_u64, opening);
        for _ in 0..count {
            let next_day = day.checked_add(days.read_leb128()?);
            day = next_day.filter(|day| *day <= LAST_DAY).ok_or("a day is out of reach")?;
            let cents = amounts.read_zigzag()?;
            balance = balance.checked_add(cents).ok_or("a balance is out of reach")?;
            let label = labels.get(which.read_leb128_usize()?).ok_or("a line has no label")?;
            lines.push(Line { day, label: label.clone(), cents, balance });
        }
        for stream in [days, which, amounts] {
            stream.expect_end()?;
        }
        Ok(Self { style, has_windows_ends, titles, opening, lines })
    }

    /// The lines of a month, `2027-03`, as the bank wrote them, then what came in, what went out, and what was left.
    pub fn month(&self, month: &str) -> Option<String> {
        let start = format!("{month}-");
        let is_there = |line: &&Line| month.len() == 7 && day_text(line.day).starts_with(&start);
        let lines: Vec<&Line> = self.lines.iter().filter(is_there).collect();
        let last = lines.last()?;
        let (mut came_in, mut went_out) = (0, 0);
        for line in &lines {
            if line.cents > 0 { came_in += line.cents } else { went_out += line.cents }
        }
        let [came_in, went_out, left] =
            [came_in, went_out, last.balance].map(|cents| self.style.written(cents));
        let shown: String = lines.iter().map(|line| self.text_of(line) + "\n").collect();
        Some(format!("{shown}in {came_in}, out {went_out}, left {left}"))
    }

    fn text_of(&self, line: &Line) -> String {
        let (day, separator) = (day_text(line.day), self.style.separator());
        let [cents, balance] = [line.cents, line.balance].map(|cents| self.style.written(cents));
        [day.as_str(), &line.label, &cents, &balance].join(&separator.to_string())
    }
}

/// The table, letter for letter.
impl fmt::Display for Statement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let end = if self.has_windows_ends { WINDOWS_LINE_END } else { "\n" };
        write!(formatter, "{}{end}", self.titles)?;
        self.lines.iter().try_for_each(|line| write!(formatter, "{}{end}", self.text_of(line)))
    }
}

/// `2027-01-04,RENT, FIRST FLOOR,-845.00,995.22`: the label is all that is between the day and the two amounts, whatever it holds.
fn read_line(style: Style, text: &str) -> Result<Line, String> {
    let separator = style.separator();
    let cells = text.split_once(separator).and_then(|(day, rest)| {
        let (rest, balance) = rest.rsplit_once(separator)?;
        let (label, cents) = rest.rsplit_once(separator)?;
        Some((day, label, cents, balance))
    });
    let (day, label, cents, balance) =
        cells.ok_or("a date, a label and two amounts are expected")?;
    let seconds = seconds_of(day).ok().filter(|_| day.len() == "2027-01-04".len());
    let seconds = seconds.ok_or_else(|| format!("`{day}`: a day is written 2027-01-04"))?;
    if label.contains('\r') {
        return Err("the ends of the lines are not all alike".to_owned());
    }
    Ok(Line {
        day: seconds / SECONDS_IN_A_DAY,
        label: label.to_owned(),
        cents: style.cents_of(cents)?,
        balance: style.cents_of(balance)?,
    })
}

fn day_text(day: u64) -> String {
    written_day(day * SECONDS_IN_A_DAY)
}

/// Each label is written once, and each line has its number.
#[derive(Default)]
struct Labels<'lines> {
    numbers: HashMap<&'lines str, u64>,
    texts: Vec<u8>,
}

impl<'lines> Labels<'lines> {
    fn number_of(&mut self, label: &'lines str) -> u64 {
        let next = self.numbers.len() as u64;
        *self.numbers.entry(label).or_insert_with(|| {
            write_text(&mut self.texts, label);
            next
        })
    }
}

fn read_labels(bytes: &[u8]) -> Result<Vec<String>, Box<dyn Error>> {
    let mut texts = StreamCursor::new("texts of the labels", bytes);
    let mut labels = Vec::new();
    while texts.expect_end().is_err() {
        labels.push(read_text(&mut texts)?);
    }
    Ok(labels)
}

fn write_text(output: &mut Vec<u8>, text: &str) {
    write_leb128(output, text.len() as u64);
    output.extend_from_slice(text.as_bytes());
}

fn read_text(stream: &mut StreamCursor<'_, &'static str>) -> Result<String, Box<dyn Error>> {
    let length = stream.read_leb128_usize()?;
    Ok(str::from_utf8(stream.read_bytes(length)?)?.to_owned())
}

fn read_flag(stream: &mut StreamCursor<'_, &'static str>) -> Result<bool, Box<dyn Error>> {
    match stream.read_leb128()? {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(format!("{other} is neither yes nor no").into()),
    }
}
