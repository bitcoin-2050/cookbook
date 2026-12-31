//! A small list that a program keeps, and that nobody cuts without being seen: its last line is the SHA-256 of the others. A list of what is
//! refused that lost its end would let something in.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File};
use std::path::Path;

use bitcoin2050_primitives::{Sha256, hex};

use crate::files::{Readers, named, open_lock, replace, with_ending};

const SHA256_DIGITS: usize = 64;

/// Writes these lines in the place of the list, each with its end. Hold the lock from the reading to here.
pub fn write_list(path: &Path, lines: &str) -> Result<(), String> {
    let text = format!("{lines}{}\n", hex::encode(&Sha256::digest(lines.as_bytes())));
    replace(path, Readers::Everybody, text.as_bytes()).map_err(|error| named(path, &error))
}

/// The lines of the list, if all of them are there.
pub fn read_list(path: &Path) -> Result<String, String> {
    let mut text = fs::read_to_string(path).map_err(|error| named(path, &error))?;
    let start = text.trim_end().len().checked_sub(SHA256_DIGITS);
    let parts = start.and_then(|start| text.split_at_checked(start));
    let whole = parts
        .filter(|(lines, sum)| sum.trim_end() == hex::encode(&Sha256::digest(lines.as_bytes())))
        .map(|(lines, _)| lines.len());
    text.truncate(whole.ok_or_else(|| named(path, &"this list was cut or changed"))?);
    Ok(text)
}

/// Two programs at once would lose what one of them writes: the second one waits here. The lock is a file beside the list, and goes with what this
/// returns.
pub fn lock_for(path: &Path) -> Result<File, String> {
    let lock_file = with_ending(path, ".lock");
    let lock = open_lock(&lock_file).map_err(|error| named(&lock_file, &error))?;
    lock.lock().map_err(|error| named(&lock_file, &error))?;
    Ok(lock)
}
