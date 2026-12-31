//! A file of lines that never holds half of one, whatever a power cut or a full disk did. One program at a time writes in it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::files::{Readers, named, open_ours, replace};

/// Whether the disk must have the lines before the program goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    ForTheDisk,
    No,
}

/// The text on one line, with the letters that no screen shows written `\x09`: a machine may put a tab in what it says, and that is no reason to
/// lose it. Nothing when it has an end of line, which would make two lines of it.
pub fn on_one_line(text: &str) -> Option<String> {
    let shown = |letter: char| {
        if letter.is_control() {
            format!("\\x{:02X}", u32::from(letter))
        } else {
            letter.to_string()
        }
    };
    let is_one_line = !text.contains(['\n', '\r']);
    is_one_line.then(|| text.chars().map(shown).collect())
}

pub struct WholeLines {
    path: PathBuf,
    /// Nothing when the disk did not let us open it again.
    file: Option<File>,
    /// Where the last whole line ends.
    whole_bytes: u64,
    half_line: String,
}

impl WholeLines {
    /// Opens the file, or makes it, and gives its lines. Half a line after a power cut is not one of them: nobody was told that it was written. It
    /// stays in the file until something is written in its place. Show `half_line` all the same: a disk that has lost the end of a whole line leaves
    /// the same thing.
    pub fn open(path: &Path) -> Result<(Self, String), String> {
        let open = || -> io::Result<(File, u64, Vec<u8>, Vec<u8>)> {
            // To write, and not to append: Windows lets nobody shorten a file that is open to append.
            let mut options = OpenOptions::new();
            let mut file =
                open_ours(path, options.read(true).write(true).create(true).truncate(false))?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            let whole = bytes.iter().rposition(|letter| *letter == b'\n').map_or(0, |end| end + 1);
            let half = bytes.split_off(whole);
            Ok((file, whole as u64, bytes, half))
        };
        let (file, whole_bytes, bytes, half) = open().map_err(|error| named(path, &error))?;
        let [lines, half_line] =
            [bytes, half].map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        Ok((Self { path: path.to_owned(), file: Some(file), whole_bytes, half_line }, lines))
    }

    /// What was behind the last whole line when the file opened, and goes away with the next one: nothing most of the time.
    pub fn half_line(&self) -> &str {
        &self.half_line
    }

    /// The size of the file, up to the end of its last whole line.
    pub fn whole_bytes(&self) -> u64 {
        self.whole_bytes
    }

    /// Adds whole lines, all of them or none: when the disk is full in the middle of one, no half of it stays. If even that cannot be done,
    /// every other line is refused until the file can be made whole again.
    pub fn add(&mut self, lines: &str, wait: Wait) -> Result<(), String> {
        self.write(lines, wait).map_err(|error| named(&self.path, &error))
    }

    fn write(&mut self, lines: &str, wait: Wait) -> io::Result<()> {
        let file = open_file(&mut self.file)?;
        file.set_len(self.whole_bytes)?;
        file.seek(SeekFrom::Start(self.whole_bytes))?;
        let mut written = file.write_all(lines.as_bytes());
        if wait == Wait::ForTheDisk {
            written = written.and_then(|()| file.sync_data());
        }
        written.inspect_err(|_| {
            // Whoever reads the file before the next line finds no half of this one.
            file.set_len(self.whole_bytes).ok();
        })?;
        self.whole_bytes += lines.len() as u64;
        Ok(())
    }

    /// Comes back once every line is on the disk.
    pub fn keep(&mut self) -> Result<(), String> {
        let kept = open_file(&mut self.file).and_then(|file| file.sync_data());
        kept.map_err(|error| named(&self.path, &error))
    }

    /// Puts these lines in the place of all the others. A power cut or a full disk leaves the old ones or the new ones, all of them.
    pub fn begin_again(&mut self, lines: &str) -> Result<(), String> {
        // Windows puts no file in the place of one that is open.
        self.file = None;
        let replaced = replace(&self.path, Readers::OwnerOnly, lines.as_bytes());
        // What is there now, new or old, is what the next line comes after.
        *self = Self::open(&self.path)?.0;
        replaced.map_err(|error| named(&self.path, &error))
    }
}

fn open_file(file: &mut Option<File>) -> io::Result<&mut File> {
    file.as_mut().ok_or_else(|| io::Error::other("it could not be opened again: start again"))
}
