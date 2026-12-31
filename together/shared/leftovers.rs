//! What a power cut leaves of the files that `whole_file.rs` writes: half of one, under a name of its own.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::io;
use std::path::Path;

/// After the name of the file: sixteen digits, that no other file has.
const DIGITS: usize = 16;

/// Takes them all out of a folder: `116.block.0f3c5a7e9b1d2468.unfinished`. Call it when no other program writes there.
pub fn remove_leftovers(folder: &Path) -> Result<(), String> {
    let in_folder = |error: io::Error| format!("{}: {error}", folder.display());
    for entry in fs::read_dir(folder).map_err(in_folder)? {
        let entry = entry.map_err(in_folder)?;
        if entry.file_name().to_str().is_some_and(is_a_leftover) {
            fs::remove_file(entry.path()).map_err(in_folder)?;
        }
    }
    Ok(())
}

fn is_a_leftover(name: &str) -> bool {
    let digits = name.strip_suffix(".unfinished").and_then(|name| name.rsplit_once('.'));
    digits.is_some_and(|(_, digits)| {
        digits.len() == DIGITS && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    })
}
