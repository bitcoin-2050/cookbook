//! What a device cannot lose in thirty years, in two files. A disk loses a bit one day: one good file is then enough.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::path::Path;

use crate::files::{Readers, named, read_small, replace, with_ending};

/// At the end of the name of the second file.
const COPY: &str = ".copy";

/// Writes both, unless they are there already. The copy comes first, so it is never older than the other one: what the device refuses today does not come
/// back with it. Hold a lock.
pub fn keep_twice(path: &Path, bytes: &[u8]) -> Result<(), String> {
    for path in [&with_ending(path, COPY), path] {
        if fs::read(path).is_ok_and(|there| there == bytes) {
            continue;
        }
        replace(path, Readers::Everybody, bytes).map_err(|error| named(path, &error))?;
    }
    Ok(())
}

/// What `open` makes of the file, or of its copy when the file is missing or damaged. Nothing when neither is there. `open` must see that a bit has changed,
/// by a signature or a SHA-256.
pub fn read_kept<Content>(
    path: &Path,
    most_bytes: usize,
    open: impl Fn(&[u8]) -> Result<Content, String>,
) -> Result<Option<Content>, String> {
    let copy = with_ending(path, COPY);
    // What cannot be looked at may be there: reading it tells why, or the other file is good.
    let is_there = |path: &Path| path.try_exists().unwrap_or(true);
    if !is_there(path) && !is_there(&copy) {
        return Ok(None);
    }
    let read = |path: &Path| {
        let bytes = read_small(path, most_bytes)?;
        open(&bytes).map_err(|why| named(path, &why))
    };
    // When both are bad, the reason of the first one is told.
    read(path).or_else(|why| read(&copy).map_err(|_| why)).map(Some)
}
