//! Looks for a word in compressed logs, a little of each at a time.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::{self, BufRead, Read};

use bitcoin2050_zstd::DecodeError;
use bitcoin2050_zstd::stream::{read::Decoder, refusal_of};

/// A log has no such line. Without a limit, a file made on purpose would fill the memory with one.
const LONGEST_LINE_BYTES: u64 = 16 << 20;

#[derive(Debug, PartialEq, Eq)]
pub enum EndOfLog {
    Whole,
    /// The program that writes it is still running, or was stopped. Every line before was read.
    Cut,
}

/// Calls `found` with the number of each line that holds `word`, from 1, and the line.
pub fn search(
    log: impl Read,
    word: &[u8],
    mut found: impl FnMut(u64, &[u8]) -> io::Result<()>,
) -> io::Result<EndOfLog> {
    let mut log = Decoder::new(log); // it is a `BufRead`: it gives lines by itself
    let (mut line, mut number) = (Vec::new(), 0);
    loop {
        line.clear();
        // Bytes, not text: one line that is not in UTF-8 does not stop the search.
        let read = log.by_ref().take(LONGEST_LINE_BYTES).read_until(b'\n', &mut line);
        let is_cut = matches!(&read, Err(error) if is_missing_its_end(error));
        if !is_cut && read? as u64 == LONGEST_LINE_BYTES {
            return Err(io::Error::other(format!("line {} is too long for a log", number + 1)));
        }
        if !line.is_empty() {
            number += 1;
            let line = line.strip_suffix(b"\n").unwrap_or(&line);
            if holds(line, word) {
                found(number, line)?;
            }
        }
        if is_cut {
            return Ok(EndOfLog::Cut);
        }
        if line.is_empty() {
            return Ok(EndOfLog::Whole);
        }
    }
}

/// The log of today may still be empty: its first part is not written yet.
fn is_missing_its_end(error: &io::Error) -> bool {
    matches!(refusal_of(error), Some(DecodeError::Truncated { .. } | DecodeError::NoFrame))
}

fn holds(line: &[u8], word: &[u8]) -> bool {
    let Some((first, rest)) = word.split_first() else {
        return true;
    };
    // Most lines are left behind on the first letter alone.
    let mut line = line;
    while let Some(place) = line.iter().position(|byte| byte == first) {
        line = &line[place + 1..];
        if line.starts_with(rest) {
            return true;
        }
    }
    false
}
