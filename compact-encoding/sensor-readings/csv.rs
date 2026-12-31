//! Readings as lines of text: a time in seconds since 1970, a sensor and its value, `1767225600,garden,-2.35`.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::BufRead;

use crate::readings::Reading;

/// An invisible sign that Excel puts at the start of a text.
const EXCEL_MARK: char = '\u{feff}';

/// The first line may be that of the titles, and empty lines are nothing. The errors give the number of the line.
pub fn read_csv(mut lines: impl BufRead) -> Result<Vec<Reading>, Box<dyn Error>> {
    let (mut readings, mut line, mut has_its_end) = (Vec::new(), String::new(), true);
    for number in 1.. {
        line.clear();
        let read = lines.read_line(&mut line).map_err(|error| format!("line {number}: {error}"))?;
        if read == 0 {
            break;
        }
        has_its_end = line.ends_with('\n');
        let line = line.trim_end_matches(['\r', '\n']);
        let line = if number == 1 { line.trim_start_matches(EXCEL_MARK) } else { line };
        if line.trim().is_empty() || (number == 1 && has_titles(line)) {
            continue;
        }
        let reading = reading_of(line);
        let reading = reading.ok_or_else(|| {
            format!("line {number}: {line:?} is not like 1767225600,garden,-2.35")
        })?;
        readings.push(reading);
    }
    if readings.is_empty() {
        return Err("there is no reading in it".into()); // whoever wrote it may have failed
    }
    if !has_its_end {
        // A number that has lost its last digit is a number too.
        return Err("the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line".into());
    }
    Ok(readings)
}

/// `time,sensor,value`, with or without quotes: there is no number at either end.
fn has_titles(line: &str) -> bool {
    let is_a_number = |field: Option<&str>| {
        let field = field.unwrap_or_default().trim_start_matches('"');
        field.starts_with(|letter: char| letter.is_ascii_digit() || "+-.".contains(letter))
    };
    !is_a_number(line.split(',').next()) && !is_a_number(line.split(',').nth(2))
}

pub fn reading_of(line: &str) -> Option<Reading> {
    let (time, rest) = line.split_once(',')?;
    let (sensor, value) = rest.split_once(',')?;
    Some(Reading {
        time_seconds: time.parse().ok()?,
        sensor: sensor.to_owned(),
        hundredths: hundredths_of(value)?,
    })
}

/// `-2.3` is -230. Two digits after the point at most: a third one would be lost without a word.
fn hundredths_of(value: &str) -> Option<i64> {
    let (sign, digits) = value.strip_prefix('-').map_or((1, value), |digits| (-1, digits));
    let (whole, decimals) = digits.split_once('.').unwrap_or((digits, "0"));
    let are_digits = [whole, decimals]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    if !are_digits || decimals.len() > 2 {
        return None;
    }
    let hundredths: i64 = format!("{whole}{decimals:0<2}").parse().ok()?;
    Some(sign * hundredths)
}

pub fn line_of(reading: &Reading) -> String {
    let sign = if reading.hundredths < 0 { "-" } else { "" };
    let size = reading.hundredths.unsigned_abs();
    let (time, sensor) = (reading.time_seconds, &reading.sensor);
    format!("{time},{sensor},{sign}{}.{:02}\n", size / 100, size % 100)
}
