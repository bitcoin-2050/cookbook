//! What came through a pipe, in a file of its own that has no name any more: when the program ends, even killed, nothing of it stays.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

/// Each copy of a pipe has a name of its own, for a moment.
static COPIES: AtomicU32 = AtomicU32::new(0);

pub fn copy_of(pipe: &mut impl Read) -> io::Result<File> {
    let number = COPIES.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("compared-{}-{number}", std::process::id()));
    let mut copy = create_for_us_alone(path)?;
    io::copy(pipe, &mut copy)?;
    Ok(copy)
}

#[cfg(unix)]
fn create_for_us_alone(path: PathBuf) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = OpenOptions::new();
    let file = options.read(true).write(true).create_new(true).mode(0o600).open(&path)?;
    std::fs::remove_file(path)?; // an open file lives until it is closed
    Ok(file)
}

#[cfg(windows)]
fn create_for_us_alone(path: PathBuf) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    /// `GENERIC_READ`, `GENERIC_WRITE` and `DELETE`, then `FILE_FLAG_DELETE_ON_CLOSE`: the system removes the file with its last handle.
    const READ_WRITE_AND_DELETE: u32 = 0x8000_0000 | 0x4000_0000 | 0x0001_0000;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let mut options = OpenOptions::new();
    options.access_mode(READ_WRITE_AND_DELETE).custom_flags(DELETE_ON_CLOSE);
    options.write(true).create_new(true).open(path)
}

/// Reads a file from a place, whatever the other threads read of it.
pub struct ReadFrom<'file> {
    pub file: &'file File,
    pub place: u64,
}

impl Read for ReadFrom<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        #[cfg(unix)]
        let count = std::os::unix::fs::FileExt::read_at(self.file, buffer, self.place)?;
        #[cfg(windows)]
        let count = std::os::windows::fs::FileExt::seek_read(self.file, buffer, self.place)?;
        self.place += count as u64;
        Ok(count)
    }
}
