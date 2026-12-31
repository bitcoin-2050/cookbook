//! What a meter says every quarter of an hour, and 256 sums that stand for a whole day of a post: two computers compare them, and send
//! again only what differs.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};

use crate::clock::{seconds_of, written};
use crate::lists::{Printer, Sum};

pub const SECONDS_IN_A_QUARTER: u64 = 900;
const QUARTERS_IN_A_DAY: u32 = 96;
const TITLE: &str = "meter,time,index_wh";
/// Two million kilowatt-hours a day for five hundred years. Past that, the line is damaged.
const MOST_INDEX_WH: u64 = 1_000_000_000_000_000;
const DRAWERS: usize = 256;

/// The index that a meter shows: it only goes up, and the month is the difference between two of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Reading {
    pub meter: u64,
    /// Quarters of an hour since 1970, UTC: a day has 96 of them, also when the clocks change.
    pub quarter: u32,
    pub index_wh: u64,
}

impl Reading {
    pub const BYTES: usize = 20;

    /// `4711,2027-06-12 09:15,1234567`.
    pub fn read(line: &str) -> Result<Self, String> {
        let cells: Vec<&str> = line.trim_end().split(',').collect();
        let [meter, time, index_wh] = cells[..] else {
            return Err(format!("{TITLE} are expected"));
        };
        let number = |cell: &str| cell.parse().map_err(|_| format!("{cell:?} is no number"));
        let seconds = seconds_of(time)?;
        let quarter = u32::try_from(seconds / SECONDS_IN_A_QUARTER).ok();
        let quarter = quarter.filter(|_| seconds % SECONDS_IN_A_QUARTER == 0);
        let quarter = quarter.ok_or_else(|| format!("{time} is no quarter of an hour"))?;
        let reading = Self { meter: number(meter)?, quarter, index_wh: number(index_wh)? };
        reading.checked().ok_or_else(|| format!("{index_wh} Wh is too much for a meter"))
    }

    fn checked(self) -> Option<Self> {
        (self.index_wh <= MOST_INDEX_WH).then_some(self)
    }

    /// A table with its line of titles, and a line for each reading. A concentrator that repeats one gives it once.
    pub fn read_all(table: &str) -> Result<Vec<Self>, String> {
        let mut lines = (1..).zip(table.lines());
        if lines.next().is_none_or(|(_, titles)| titles.trim_end() != TITLE) {
            return Err(format!("line 1: {TITLE} are expected"));
        }
        let read = |(number, line): (u32, &str)| {
            Self::read(line).map_err(|why| format!("line {number}: {why}"))
        };
        let mut readings: Vec<Self> = lines.map(read).collect::<Result<_, _>>()?;
        if !table.ends_with('\n') {
            // A number that has lost its last digit is a number too, and the first index that comes is kept.
            return Err(
                "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line".to_owned()
            );
        }
        readings.sort_unstable();
        readings.dedup();
        Ok(readings)
    }

    pub fn to_bytes(self) -> [u8; Self::BYTES] {
        let mut bytes = [0; Self::BYTES];
        bytes[..8].copy_from_slice(&self.meter.to_be_bytes());
        bytes[8..12].copy_from_slice(&self.quarter.to_be_bytes());
        bytes[12..].copy_from_slice(&self.index_wh.to_be_bytes());
        bytes
    }

    /// The readings of a message. Nothing if it was cut, or if one of them cannot be.
    pub fn from_message(bytes: &[u8]) -> Option<Vec<Self>> {
        let (readings, rest) = bytes.as_chunks::<{ Self::BYTES }>();
        let read = |bytes: &[u8; Self::BYTES]| {
            Self {
                meter: u64::from_be_bytes(*bytes.first_chunk()?),
                quarter: u32::from_be_bytes(*bytes[8..].first_chunk()?),
                index_wh: u64::from_be_bytes(*bytes.last_chunk()?),
            }
            .checked()
        };
        let readings = readings.iter().map(read).collect::<Option<_>>()?;
        rest.is_empty().then_some(readings)
    }

    pub fn seconds(self) -> u64 {
        u64::from(self.quarter) * SECONDS_IN_A_QUARTER
    }

    /// Days since 1970.
    pub fn day(self) -> u32 {
        self.quarter / QUARTERS_IN_A_DAY
    }
}

impl Display for Reading {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(text, "meter {}, {}: {} Wh", self.meter, written(self.seconds()), self.index_wh)
    }
}

/// The same meter and the same quarter, and two indexes. Nobody here can tell which one is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contradiction {
    pub said: Reading,
    pub kept_wh: u64,
}

impl Display for Contradiction {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(text, "{}, and {} Wh is kept", self.said, self.kept_wh)
    }
}

/// A day of one post: each reading falls in one of 256 drawers, and each drawer has a sum that no order changes.
#[derive(Clone)]
pub struct DaySums(Vec<(Sum, u64)>);

impl Default for DaySums {
    fn default() -> Self {
        Self(vec![Default::default(); DRAWERS])
    }
}

impl DaySums {
    pub fn of(readings: &[Reading], printer: &Printer) -> Self {
        let mut sums = Self::default();
        for reading in readings {
            sums.add(*reading, printer);
        }
        sums
    }

    pub fn add(&mut self, reading: Reading, printer: &Printer) {
        let print = printer.print_of(&reading.to_bytes());
        let (sum, count) = &mut self.0[usize::from(Sum::drawer_of(&print))];
        sum.add(&print);
        *count += 1;
    }

    pub fn count(&self) -> u64 {
        self.0.iter().map(|(_, count)| count).sum()
    }

    /// A line for each drawer, 18 kilobytes whatever the day: what travels.
    pub fn text(&self) -> String {
        self.0.iter().map(|(sum, count)| format!("{} {count}\n", sum.in_words())).collect()
    }

    /// Whether each drawer differs from the one of another computer, and how many readings are there.
    pub fn against(&self, theirs: &str) -> Option<([bool; DRAWERS], u64)> {
        let (mut differs, mut count) = ([false; DRAWERS], 0_u64);
        let (ours, theirs) = (self.text(), theirs.lines().collect::<Vec<_>>());
        if theirs.len() != DRAWERS {
            return None;
        }
        for (place, (ours, theirs)) in ours.lines().zip(theirs).enumerate() {
            differs[place] = ours != theirs;
            count = count.checked_add(theirs.split_once(' ')?.1.parse().ok()?)?;
        }
        Some((differs, count))
    }
}

/// The readings of the drawers that differ: two hundred of a day of twenty-four thousand, when one of them is missing.
pub fn in_drawers(readings: &[Reading], printer: &Printer, differs: &[bool]) -> Vec<Reading> {
    let is_in = |reading: &&Reading| {
        differs[usize::from(Sum::drawer_of(&printer.print_of(&reading.to_bytes())))]
    };
    readings.iter().filter(is_in).copied().collect()
}
