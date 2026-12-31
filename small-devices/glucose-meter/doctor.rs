//! On the computer of the doctor: what the last months say, with the pairing key of the reader.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use crate::device::{DAY_STARTS, Day, HEADER_BYTES, NO_MEASURE, days};
use crate::sealed::{Archive, Saved};

/// What most people with diabetes aim at, in milligrams per decilitre.
const TARGET: RangeInclusive<i32> = 70..=180;

/// A reader that starts again leaves out up to fifteen numbers.
const MOST_LEFT_OUT: u32 = 16;

/// The days of a memory, in the order in which the reader wrote them. `first` is what the pairing key starts with.
pub fn read(memory: &[u8], first: Saved) -> Vec<Day> {
    let mut archive = Archive::new(first);
    // Read as a larger one, a chip begins again at its end, and gives the same days twice. The number of its seal says that a day is the same.
    let found = days(memory, &mut archive).map(|found| (found.seal_number, found.day));
    BTreeMap::from_iter(found).into_values().collect()
}

/// A flat battery may set the clock of a reader back, and it counts its days from there: they are other days than those that had these numbers
/// before. Each stretch is looked at alone.
pub fn stretches(days: &[Day]) -> impl Iterator<Item = &[Day]> {
    days.chunk_by(|one, next| one.number < next.number)
}

/// The days that are not there, between the first one and the last one of a stretch. Their place in the memory is damaged, or the battery was flat.
pub fn missing(days: &[Day]) -> Vec<RangeInclusive<u16>> {
    let pairs = days.windows(2).map(|pair| (pair[0].number, pair[1].number));
    pairs
        .filter(|(before, after)| after - before > 1)
        .map(|(before, after)| before + 1..=after - 1)
        .collect()
}

/// Whether a day follows the last one, and does not open: the battery cut it, or its place is damaged.
pub fn is_cut_after_the_last(memory: &[u8], first: Saved) -> bool {
    let mut archive = Archive::new(first);
    let Some(last) = days(memory, &mut archive).max_by_key(|found| found.seal_number) else {
        return false;
    };
    // The memory is a ring: most of the time, what comes there is what is left of an old day.
    let after: Vec<u8> =
        memory.iter().cycle().skip(last.end).take(HEADER_BYTES + 4).copied().collect();
    let number = after.last_chunk().map_or(0, |number| u32::from_be_bytes(*number));
    let next_numbers = 1..=MOST_LEFT_OUT;
    after.first() == Some(&DAY_STARTS)
        && number.checked_sub(last.seal_number).is_some_and(|step| next_numbers.contains(&step))
}

pub struct Summary {
    pub average: usize,
    /// How many measures there are, and how many of them are below, in and above the target.
    pub measures: usize,
    pub below: usize,
    pub in_target: usize,
    pub above: usize,
}

impl Summary {
    /// What part of the measures this is, to a tenth of a percent. Some minutes too low in a month are never told as none.
    pub fn percent(&self, count: usize) -> String {
        let tenths = (count * 1_000 + self.measures / 2) / self.measures;
        match (tenths, count) {
            (0, 1..) => "less than 0.1".to_owned(),
            (1_000, _) if count < self.measures => "more than 99.9".to_owned(),
            _ => format!("{}.{}", tenths / 10, tenths % 10),
        }
    }
}

/// Nothing when the sensor never spoke.
pub fn summary(days: &[Day]) -> Option<Summary> {
    let measures: Vec<i32> = days
        .iter()
        .flat_map(|day| &day.measures)
        .copied()
        .filter(|measure| *measure != NO_MEASURE)
        .collect();
    if measures.is_empty() {
        return None;
    }
    let count_of = |is_counted: &dyn Fn(i32) -> bool| {
        measures.iter().filter(|measure| is_counted(**measure)).count()
    };
    let sum: usize = measures.iter().map(|measure| measure.unsigned_abs() as usize).sum();
    Some(Summary {
        average: (sum + measures.len() / 2) / measures.len(),
        measures: measures.len(),
        below: count_of(&|measure| measure < *TARGET.start()),
        in_target: count_of(&|measure| TARGET.contains(&measure)),
        above: count_of(&|measure| measure > *TARGET.end()),
    })
}
