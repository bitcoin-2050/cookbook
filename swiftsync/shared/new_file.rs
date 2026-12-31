//! A file that is there whole, or not at all, and that never replaces another.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use crate::held_file;

pub fn write_new(file: &str, bytes: &[u8]) -> Result<(), String> {
    let named = |error: io::Error| match error.kind() {
        ErrorKind::AlreadyExists => format!("{file}: it is there already, and is not replaced"),
        _ => format!("{file}: {error}"),
    };
    let path = Path::new(file);
    if path.try_exists().map_err(named)? {
        return Err(named(ErrorKind::AlreadyExists.into()));
    }
    let unfinished = format!("{file}.{}.unfinished", std::process::id());
    let unfinished = Path::new(&unfinished);
    // What a program of the same number left when it was cut, or a link that somebody put there: it goes away, and is never followed.
    fs::remove_file(unfinished).ok();
    let mut output = File::create_new(unfinished).map_err(named)?;
    let written = output.write_all(bytes).and_then(|()| output.sync_all());
    drop(output);
    written.and_then(|()| rename_to_free(unfinished, path)).map_err(|error| {
        let _ = fs::remove_file(unfinished); // the first error is the one to say
        named(error)
    })
}

/// `rename` alone would write over a file that came while we were writing ours.
pub fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        Err(_) => rename_alone(from, to),
    }
}

/// For a disk that knows no second name for a file, as most USB sticks. An empty file holds the name for us until ours takes its place: `rename` alone would
/// say to two programs at once that it is done, and keep the last one.
pub fn rename_alone(from: &Path, to: &Path) -> io::Result<()> {
    File::create_new(to)?;
    held_file::rename(from, to).inspect_err(|_| {
        fs::remove_file(to).ok(); // the empty one
    })
}
