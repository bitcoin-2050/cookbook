//! On the ship, when the box is an ordinary computer, a Raspberry Pi for example: its key and what waits are in files, and a cut of power takes no
//! report.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::VecDeque;
use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::device::{MESSAGES_PER_KEY, Report, Reporter, Waiting};
use crate::key_files::{KeptFile, KeptLine, read_key, without_its_check};
use crate::numbers;
use crate::sealed::{Direction, KEY_BYTES, Sealer};

use crate::held_file;

/// The box of the ship. Each thing that it does is in a file before the next one.
pub struct Aboard {
    reporter: Reporter<KeptLine>,
    /// Beside the key: `box.key.waiting`.
    file: KeptFile,
    /// Of the pairing that these reports are for.
    mark: [u8; KEY_BYTES],
}

impl Aboard {
    /// When your program starts, for the first time or not. `key_file` came by cable.
    pub fn start(key_file: &Path) -> Result<Self, Box<dyn Error>> {
        let (saved, kept) = KeptLine::beside(key_file, Direction::FromDevice, MESSAGES_PER_KEY)?;
        let mark = read_key(key_file)?.mark().ok_or("no mark for this key")?;
        let file = KeptFile(with_ending(key_file, ".waiting"));
        let waiting = read_waiting(&file.0, &mark)?;
        Ok(Self { reporter: Reporter::new(Sealer::new(saved, kept), waiting), file, mark })
    }

    /// Each time that you measure.
    pub fn add(&mut self, report: Report) -> Result<(), Box<dyn Error>> {
        self.reporter.add(report)?;
        self.write()
    }

    /// Does not wait for a full message: when the anchor drags, or water comes in.
    pub fn close_message(&mut self) -> Result<(), Box<dyn Error>> {
        self.reporter.close_message()?;
        self.write()
    }

    /// Each time that the modem sees a satellite. `send` says whether the message went. Gives how many are left.
    pub fn send(&mut self, send: impl FnMut(&[u8]) -> bool) -> Result<usize, Box<dyn Error>> {
        let before = self.reporter.waiting().messages.len();
        let left = self.reporter.send(send);
        if left < before {
            // The power goes before this is written? The same message leaves again, and the office takes it once.
            self.write()?;
        }
        Ok(left)
    }

    pub fn waiting(&self) -> &Waiting {
        self.reporter.waiting()
    }

    fn write(&self) -> Result<(), Box<dyn Error>> {
        let bytes = [&self.mark[..], &to_bytes(self.reporter.waiting())].concat();
        let written = self.file.replace_with(&bytes);
        written.map_err(|error| format!("{}: {error}", self.file.0.display()).into())
    }
}

/// How many messages wait, each one behind its length, then the reports that gather.
fn to_bytes(waiting: &Waiting) -> Vec<u8> {
    let mut bytes = (waiting.messages.len() as u32).to_be_bytes().to_vec();
    for message in &waiting.messages {
        bytes.extend((message.len() as u32).to_be_bytes());
        bytes.extend(message);
    }
    bytes.extend(numbers::to_bytes(&waiting.gathered));
    bytes
}

fn from_bytes(bytes: &[u8]) -> Option<Waiting> {
    let (count, mut left) = split_number(bytes)?;
    let mut messages = VecDeque::new();
    for _ in 0..count {
        let (length, after) = split_number(left)?;
        let (message, after) = after.split_at_checked(length as usize)?;
        messages.push_back(message.to_vec());
        left = after;
    }
    Some(Waiting { gathered: numbers::from_bytes(left)?, messages })
}

fn split_number(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let (number, rest) = bytes.split_first_chunk()?;
    Some((u32::from_be_bytes(*number), rest))
}

/// Nothing when the box starts for the first time, or when a new key was given to it since.
fn read_waiting(path: &Path, mark: &[u8; KEY_BYTES]) -> Result<Waiting, Box<dyn Error>> {
    let named = |error: std::io::Error| format!("{}: {error}", path.display());
    let written = match fs::read(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Waiting::default()),
        written => written.map_err(named)?,
    };
    let content = without_its_check(&written).and_then(|bytes| bytes.split_first_chunk());
    let waiting = match content {
        Some((of, _)) if of != mark => return Ok(Waiting::default()),
        Some((_, bytes)) => from_bytes(bytes),
        None => None,
    };
    if let Some(waiting) = waiting {
        return Ok(waiting);
    }
    // The disk has lost a bit. Nobody is there to repair it at sea: the file goes aside, for you, and the box goes on. The office sees that messages may
    // be missing.
    held_file::rename(path, with_ending(path, ".damaged")).map_err(named)?;
    Ok(Waiting::default())
}

/// After the whole name: `box.key` and `box.old` have two files.
fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    PathBuf::from(name)
}
