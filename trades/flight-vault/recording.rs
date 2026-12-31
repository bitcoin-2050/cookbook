//! The recording of a flight, a line each second, and how a minute of it is made small: each measure beside itself, and only what changes.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::Write as _;

use bitcoin2050_compact_encoding::{ByteReader, read_signed_leb128, write_signed_leb128};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::counted::counted;

pub const SECONDS_IN_A_MINUTE: usize = 60;
const MOST_COLUMNS: usize = 2_000;
/// Ten bytes for each number of a minute, at the most: what a piece may open to.
const MOST_OPENED_BYTES: u64 = (10 * MOST_COLUMNS * SECONDS_IN_A_MINUTE) as u64;
/// 9 of 22: past it, the same flight takes ten times longer, for a hundredth less.
const LEVEL: i32 = 9;

/// A line of titles, then a line of whole numbers for each second: `altitude_ft,speed_kt`, then `31000,452`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recording {
    pub columns: Vec<String>,
    pub seconds: Vec<Vec<i64>>,
}

impl Recording {
    pub fn read(csv: &str) -> Result<Self, String> {
        let mut lines = csv.lines();
        let columns: Vec<String> =
            lines.next().unwrap_or("").split(',').map(str::to_owned).collect();
        let is_a_title = |title: &String| {
            !title.is_empty()
                && title.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
        };
        if columns.len() > MOST_COLUMNS || !columns.iter().all(is_a_title) {
            return Err("the first line has the titles, in letters, digits and _".to_owned());
        }
        let mut seconds = Vec::new();
        for (number, line) in (2..).zip(lines) {
            let second: Result<Vec<i64>, _> = line.split(',').map(str::parse).collect();
            let second =
                second.map_err(|_| format!("line {number}: a whole number is expected"))?;
            if second.len() != columns.len() {
                return Err(format!(
                    "line {number}: {}, for {}",
                    counted(second.len(), "number"),
                    counted(columns.len(), "title")
                ));
            }
            seconds.push(second);
        }
        if seconds.is_empty() {
            Err("there is no second in it".to_owned())
        } else if !csv.ends_with('\n') {
            // A number that has lost its last digit is a number too.
            Err("the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line".to_owned())
        } else {
            Ok(Self { columns, seconds })
        }
    }

    pub fn csv(&self) -> String {
        let mut csv = self.columns.join(",") + "\n";
        for second in &self.seconds {
            let numbers: Vec<String> = second.iter().map(i64::to_string).collect();
            writeln!(csv, "{}", numbers.join(",")).unwrap_or_default();
        }
        csv
    }

    /// Each minute by itself, so that ten of them are read without the others.
    pub fn pieces(&self) -> Result<Vec<Vec<u8>>, String> {
        let level = CompressionLevel::new(LEVEL).map_err(|error| error.to_string())?;
        let options = EncoderOptions::new(level);
        let minutes = self.seconds.chunks(SECONDS_IN_A_MINUTE);
        Ok(minutes
            .map(|minute| compress(&into_columns(minute, self.columns.len()), &options))
            .collect())
    }
}

/// One measure after the other, each number as what changed since the second before: an altitude is a row of small numbers then.
fn into_columns(minute: &[Vec<i64>], columns: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for column in 0..columns {
        let mut before = 0_i64;
        for second in minute {
            write_signed_leb128(&mut bytes, second[column].wrapping_sub(before));
            before = second[column];
        }
    }
    bytes
}

/// The seconds of a piece. It may come from anybody: a small one that would open to gigabytes is stopped.
pub fn open_piece(piece: &[u8], columns: usize, seconds: usize) -> Result<Vec<Vec<i64>>, String> {
    const DAMAGED: &str = "this minute cannot be read";
    if columns > MOST_COLUMNS || seconds > SECONDS_IN_A_MINUTE {
        return Err(DAMAGED.to_owned());
    }
    let limits = DecoderLimits::for_output(MOST_OPENED_BYTES);
    let bytes = decompress(piece, &limits, None).map_err(|_| DAMAGED)?;
    let mut reader = ByteReader::new(&bytes);
    let mut minute = vec![vec![0; columns]; seconds];
    for column in 0..columns {
        let mut before = 0_i64;
        for second in &mut minute {
            before = before.wrapping_add(read_signed_leb128(&mut reader).map_err(|_| DAMAGED)?);
            second[column] = before;
        }
    }
    if reader.expect_end().is_ok() { Ok(minute) } else { Err(DAMAGED.to_owned()) }
}
