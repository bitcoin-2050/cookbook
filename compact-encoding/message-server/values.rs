//! The values that the server keeps, in the memory and in a small file. What it says is kept is on the disk.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::{ErrorKind, Write};
use std::ops::Bound;
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::Sha256;

use crate::messages::{Answer, Entry, Fields, MOST_ENTRIES, Request, read_entries, write_entries};
use crate::new_file::{Held, NewFile, hold, with_ending};

const HASH_BYTES: usize = 32;

pub struct Values {
    entries: BTreeMap<String, Entry>,
    last_change: u64,
    file: PathBuf,
    /// Held while the server runs: another one with the same file would write over ours.
    _held: Held,
}

impl Values {
    /// Reads the file, or begins with nothing the first time.
    pub fn open(file: &Path) -> Result<Self, Box<dyn Error>> {
        let named = |error: &dyn std::fmt::Display| format!("{}: {error}", file.display());
        let lock = with_ending(file, ".lock");
        let held = hold(&lock).map_err(|error| match error.kind() {
            ErrorKind::WouldBlock => named(&"another server has it open"),
            _ => error.to_string(),
        })?;
        let entries = match fs::read(file) {
            Ok(bytes) => entries_in(&bytes)
                .ok_or_else(|| named(&"it is damaged, put your last copy back"))?,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(named(&error).into()),
        };
        let last_change = entries.iter().map(|entry| entry.change).max().unwrap_or(0);
        let entries = entries.into_iter().map(|entry| (entry.name.clone(), entry)).collect();
        Ok(Self { entries, last_change, file: file.to_owned(), _held: held })
    }

    pub fn answer(&mut self, request: Request) -> Result<Answer, Box<dyn Error>> {
        Ok(match request {
            Request::Get { name } => {
                self.entries.get(&name).cloned().map_or(Answer::Nothing, Answer::Value)
            }
            Request::Set { name, value, seen, mark } => {
                let change = self.last_change + 1;
                self.set(Entry { name, value, change, mark }, seen)?
            }
            Request::List { after } => {
                let start = after.map_or(Bound::Unbounded, Bound::Excluded);
                let following = self.entries.range((start, Bound::Unbounded));
                Answer::List(following.map(|(_, entry)| entry.clone()).take(MOST_ENTRIES).collect())
            }
        })
    }

    /// Somebody may have written since: their value stays, and is the answer. So a program that asks twice because the first answer was lost,
    /// or whose call somebody on the way held back for an hour, never writes over what came after.
    fn set(&mut self, entry: Entry, seen: u64) -> Result<Answer, Box<dyn Error>> {
        let current = self.entries.get(&entry.name);
        if current.map_or(0, |entry| entry.change) != seen {
            return Ok(current.cloned().map_or(Answer::Nothing, Answer::Value));
        }
        let mut entries = self.entries.clone();
        entries.insert(entry.name.clone(), entry.clone());
        self.write(&entries)?;
        // Only now: nobody reads a value that a power cut could take back.
        (self.entries, self.last_change) = (entries, entry.change);
        Ok(Answer::Value(entry))
    }

    /// Under another name, down to the disk, then under its own: a power cut leaves the file before, or this one.
    fn write(&self, entries: &BTreeMap<String, Entry>) -> Result<(), Box<dyn Error>> {
        let mut content = Vec::new();
        write_entries(&mut content, &entries.values().cloned().collect::<Vec<_>>())?;
        let mut file = match fs::metadata(&self.file) {
            Ok(before) => NewFile::again(&self.file, &before)?,
            Err(_) => NewFile::create_private(&self.file)?,
        };
        file.write_all(&[&Sha256::digest(&content)[..], &content].concat())?;
        Ok(file.replace()?)
    }
}

/// The entries come after their SHA-256.
fn entries_in(bytes: &[u8]) -> Option<Vec<Entry>> {
    let (hash, content) = bytes.split_first_chunk::<HASH_BYTES>()?;
    if Sha256::digest(content) != *hash {
        return None;
    }
    let mut fields = Fields::new("values", content);
    let entries = read_entries(&mut fields).ok()?;
    fields.expect_end().ok()?;
    Some(entries)
}
