//! Keeps years of sensor readings in a small file. The recipe is in `readings.rs`, and `csv.rs` reads the lines of text.
//!
//! `sensor-readings add <file> <readings.csv>`, then `sensor-readings show <file> <sensor> <from> <to>`. A line of the CSV is a time in
//! seconds since 1970, a sensor and its value: `1767225600,garden,-2.35`. `sensor-readings example <readings.csv>` writes a week to try.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::ops::Range;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/blocks.rs"]
mod blocks;
#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/counted.rs"]
mod counted;
mod csv;
mod readings;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;

use counted::counted;
use csv::{line_of, read_csv};
use readings::{Reading, add, names_in_words, read};

const USAGE: &str =
    "usage: sensor-readings add <file> <csv> | show <file> <sensor> <from> <to> | example <csv>";

const USUAL_STEPS_IN_A_SILENCE: i64 = 10;
/// Of those that are told: a sensor that speaks when it likes has many.
const MOST_SILENCES: usize = 10;

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["--help" | "-h", ..] => command::say(USAGE),
        ["add", path, csv] => {
            let lines = File::open(csv).map_err(|error| format!("{csv}: {error}"))?;
            let readings =
                read_csv(BufReader::new(lines)).map_err(|error| format!("{csv}, {error}"))?;
            let added =
                add(Path::new(path), &readings).map_err(|error| format!("{path}: {error}"))?;
            if let Some(aside) = added.aside {
                eprintln!("the last add was cut: half a block of it is now in {}", aside.display());
            }
            if let Some(missing) = added.missing.in_words() {
                eprintln!("{path}: {missing}");
            }
            let readings = counted(readings.len() as u64, "reading");
            command::say(format!("{readings} took {} bytes", added.bytes))
        }
        ["show", path, sensor, from, to] => show(path, sensor, seconds(from)?, seconds(to)?),
        ["example", csv] => {
            let file = File::create_new(csv).map_err(|error| format!("{csv}: {error}"))?;
            let mut file = BufWriter::new(file);
            for reading in example_week() {
                file.write_all(line_of(&reading).as_bytes())?;
            }
            Ok(file.flush()?)
        }
        _ => Err(USAGE.into()),
    }
}

fn seconds(time: &str) -> Result<i64, String> {
    time.parse().map_err(|_| format!("{time}: give a time in seconds since 1970"))
}

fn show(path: &str, sensor: &str, from: i64, to: i64) -> Result<(), Box<dyn Error>> {
    let shown = readings_of(path, sensor, from..to).map_err(|error| format!("{path}: {error}"))?;
    command::screen().write_all(shown.lines.as_bytes())?;
    for (from, to) in shown.silences.iter().take(MOST_SILENCES) {
        eprintln!("{sensor}: nothing between {from} and {to}");
    }
    if let Some(others) = shown.silences.len().checked_sub(MOST_SILENCES + 1) {
        eprintln!("{sensor}: and other times without a reading, {}", others + 1);
    }
    // What can be read is there, and the program fails all the same: something is missing.
    match shown.missing {
        Some(missing) => Err(missing.into()),
        None if shown.lines.is_empty() => Err("there is no reading to show".into()),
        None => Ok(()),
    }
}

/// What `show` says of a sensor.
#[derive(Debug, PartialEq, Eq)]
struct Shown {
    /// In the order of time.
    lines: String,
    silences: Vec<(i64, i64)>,
    missing: Option<String>,
}

/// The second time of `wanted` is not part of it.
fn readings_of(path: &str, sensor: &str, wanted: Range<i64>) -> Result<Shown, Box<dyn Error>> {
    // A CSV added twice counts once. A value that was corrected later is shown after the first one: whoever inspects must see both.
    let (mut shown, mut others) = (BTreeMap::<i64, Vec<Reading>>::new(), BTreeSet::new());
    let mut is_known = false;
    let missing = read(Path::new(path), |reading| {
        if reading.sensor != sensor {
            others.insert(reading.sensor);
            return;
        }
        is_known = true;
        if wanted.contains(&reading.time_seconds) {
            let values = shown.entry(reading.time_seconds).or_default();
            values.retain(|value| *value != reading);
            values.push(reading);
        }
    })?;
    // A name typed wrong would look like a sensor that said nothing.
    if !is_known && missing.is_nothing() {
        let there_are = names_in_words(&others, 0);
        return Err(format!("no sensor is called {sensor}. There are: {there_are}").into());
    }
    Ok(Shown {
        lines: shown.values().flatten().map(line_of).collect(),
        silences: silences_of(&shown.into_keys().collect::<Vec<_>>(), &wanted),
        missing: missing.in_words().map(|missing| format!("{path}: {missing}")),
    })
}

/// A thermometer that speaks each minute says nothing for eleven: it was off, or a CSV was never added.
fn silences_in(times: &[i64]) -> Vec<(i64, i64)> {
    let longest = longest_usual_step(times);
    let steps = times.windows(2).map(|pair| (pair[0], pair[1]));
    steps.filter(|(from, to)| to.saturating_sub(*from) > longest).collect()
}

/// The same, with the start and the end of what was asked for: a sensor that stopped on the 7th was silent for the rest of the month.
fn silences_of(times: &[i64], wanted: &Range<i64>) -> Vec<(i64, i64)> {
    let (Some(first), Some(last)) = (times.first(), times.last()) else {
        return vec![(wanted.start, wanted.end)];
    };
    let longest = longest_usual_step(times);
    let mut silences = silences_in(times);
    if first.saturating_sub(wanted.start) > longest {
        silences.insert(0, (wanted.start, *first));
    }
    if wanted.end.saturating_sub(*last) > longest {
        silences.push((*last, wanted.end));
    }
    silences
}

/// What is longer than this is a silence.
fn longest_usual_step(times: &[i64]) -> i64 {
    let steps = times.windows(2).map(|pair| pair[1].saturating_sub(pair[0]));
    let mut steps: Vec<i64> = steps.collect();
    steps.sort_unstable();
    let usual = steps.get(steps.len() / 2).copied().unwrap_or_default();
    usual.saturating_mul(USUAL_STEPS_IN_A_SILENCE)
}

/// Stands for your own sensors: five thermometers, each minute, colder at night, never quite still.
fn example_week() -> impl Iterator<Item = Reading> {
    const FIRST_MINUTE: i64 = 1_767_225_600 / 60;
    const MINUTES_PER_DAY: i64 = 24 * 60;
    let rooms =
        [("cellar", 1210), ("kitchen", 1980), ("bedroom", 1760), ("attic", 1450), ("garden", -240)];
    (FIRST_MINUTE..FIRST_MINUTE + 7 * MINUTES_PER_DAY).flat_map(move |minute| {
        (0..).zip(rooms).map(move |(room, (sensor, at_night))| {
            let from_noon = (minute % MINUTES_PER_DAY - MINUTES_PER_DAY / 2).abs();
            let warmer = (MINUTES_PER_DAY / 2 - from_noon) * room / 4;
            let hundredths = at_night + warmer + trembling(minute * 5 + room);
            Reading { time_seconds: minute * 60, sensor: sensor.to_owned(), hundredths }
        })
    })
}

/// From -5 to 5, without any order that a compressor could find.
fn trembling(seed: i64) -> i64 {
    let mixed = seed.wrapping_mul(0x1E37_79B9_7F4A_7C15);
    let mixed = (mixed ^ (mixed >> 31)).wrapping_mul(0x3F58_476D_1CE4_E5B9);
    (mixed ^ (mixed >> 29)).rem_euclid(11) - 5
}

#[cfg(test)]
mod tests;
