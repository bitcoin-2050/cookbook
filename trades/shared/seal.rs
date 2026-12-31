//! A seal that people keep: 64 characters, on paper or in a small file.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::path::Path;

use bitcoin2050_primitives::hex;

use crate::files::read_small;

const SEAL_BYTES: usize = 32;
/// The 64 characters, and what an editor leaves around them.
const MOST_FILE_BYTES: usize = 200;

pub type Seal = [u8; SEAL_BYTES];

/// The seal that somebody typed, or that is in the file of this name.
pub fn seal_from(word: &str) -> Result<Seal, String> {
    if let Some(seal) = seal_of_digits(word) {
        return Ok(seal);
    }
    let kept = read_small(Path::new(word), MOST_FILE_BYTES)?;
    let digits = String::from_utf8_lossy(&kept);
    seal_of_digits(digits.trim()).ok_or_else(|| format!("{word}: a seal has 64 hexadecimal digits"))
}

pub fn seal_of_digits(digits: &str) -> Option<Seal> {
    hex::decode(digits).ok()?.try_into().ok()
}
