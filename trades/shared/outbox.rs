//! Lines that wait for somebody far away: each has a number, stays on the disk until the other end has it on theirs, and goes once.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::files::{Readers, named, open_lock, replace, with_ending};
use crate::whole_lines::{Wait, WholeLines};

/// The first line: every line up to this number has arrived, and is forgotten here.
const AFTER: &str = "after ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub number: u64,
    pub text: String,
}

/// Several programs may use it at once: one raises an alarm while another one tells those before. Each takes its turn, reads the file, and
/// changes it, so that none writes over what another one has just added.
pub struct Outbox {
    path: PathBuf,
    half_line: String,
}

/// The file, read, while no other program has it.
struct Held {
    file: WholeLines,
    after: u64,
    lines: Vec<String>,
    _turn: File,
}

impl Held {
    fn last_number(&self) -> u64 {
        self.after + self.lines.len() as u64
    }
}

impl Outbox {
    /// Opens the box, or makes it.
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut outbox = Self { path: path.to_owned(), half_line: String::new() };
        let half_line = outbox.hold()?.file.half_line().to_owned();
        outbox.half_line = half_line;
        Ok(outbox)
    }

    /// What was behind the last whole line when the box opened, and is no longer in it: half a line after a power cut, or a whole one whose end the
    /// disk has lost.
    pub fn half_line(&self) -> &str {
        &self.half_line
    }

    fn hold(&self) -> Result<Held, String> {
        let lock = with_ending(&self.path, ".lock");
        let turn = open_lock(&lock).and_then(|turn| turn.lock().map(|()| turn));
        let turn = turn.map_err(|error| named(&lock, &error))?;
        let (mut file, text) = WholeLines::open(&self.path)?;
        let mut lines = text.lines().map(str::to_owned);
        let after = match lines.next() {
            None => {
                file.begin_again(&format!("{AFTER}0\n"))?;
                0
            }
            Some(first) => {
                let after = first.strip_prefix(AFTER).and_then(|number| number.parse().ok());
                after.ok_or_else(|| named(&self.path, &"its first line is damaged"))?
            }
        };
        Ok(Held { file, after, lines: lines.collect(), _turn: turn })
    }

    /// The number of the last line that was ever added.
    pub fn last_number(&self) -> Result<u64, String> {
        Ok(self.hold()?.last_number())
    }

    /// Adds a line, on the disk before its number is told. After an error, it is not there.
    pub fn add(&self, text: &str) -> Result<u64, String> {
        if text.contains(['\n', '\r']) {
            return Err("a line has no end of line in it".to_owned());
        }
        let mut held = self.hold()?;
        held.file.add(&format!("{text}\n"), Wait::ForTheDisk)?;
        Ok(held.last_number() + 1)
    }

    /// The lines after this number, in their order.
    pub fn waiting_after(&self, number: u64) -> Result<Vec<Waiting>, String> {
        let held = self.hold()?;
        let numbered = (held.after + 1..).zip(held.lines);
        let waiting = numbered.filter(|(one, _)| *one > number);
        Ok(waiting.map(|(number, text)| Waiting { number, text }).collect())
    }

    /// The other end has every line up to this number on its disk.
    pub fn forget_up_to(&self, number: u64) -> Result<(), String> {
        let held = self.hold()?;
        let last_number = held.last_number();
        if number > last_number {
            return Err(format!(
                "the other end has line {number}, and the last one here is {last_number}"
            ));
        }
        if number <= held.after {
            return Ok(());
        }
        let count = usize::try_from(number - held.after).map_err(|error| error.to_string())?;
        let left: String = held.lines[count..].iter().map(|line| format!("{line}\n")).collect();
        let Held { file, _turn, .. } = held;
        // Windows gives no other file the name of one that is open.
        drop(file);
        // Under another name, then this one: a power cut leaves the old lines or the new ones.
        replace(&self.path, Readers::OwnerOnly, format!("{AFTER}{number}\n{left}").as_bytes())
            .map_err(|error| named(&self.path, &error))
    }
}
