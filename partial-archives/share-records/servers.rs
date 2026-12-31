//! Which server has which records. A new server takes a little from each of the others, and nothing else moves.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::num::NonZeroU16;
use std::path::Path;

use bitcoin2050_partial_archives::{ArchiveClasses, ArchiveUnit};
use bitcoin2050_primitives::Sha256;

use crate::whole_file::{open_ours, remove_unfinished, with_ending, write_whole};

/// The records are in as many parts for ever, and a server has several. Many more than you will have servers; sixty is shared
/// evenly between 2, 3, 4, 5 or 6 of them.
pub const PARTS: NonZeroU16 = match NonZeroU16::new(60) {
    Some(parts) => parts,
    None => NonZeroU16::MIN,
};

/// The parts that each server has.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Servers(pub BTreeMap<String, BTreeSet<u16>>);

/// The parts to copy from a server to another, before the new list is used.
pub type Moves = BTreeMap<(String, String), BTreeSet<u16>>;

/// The part of a record. A number goes to `number % 60`, which a database can compute too, however long it is. A name or an address has no
/// number: its fingerprint gives one, the same on every machine.
pub fn part_of(record: &str) -> u16 {
    let part_count = u64::from(PARTS.get());
    let digits = record.strip_prefix('+').unwrap_or(record).as_bytes();
    let part = if !digits.is_empty() && digits.iter().all(u8::is_ascii_digit) {
        // Digit after digit, as one divides by hand: nothing is too large.
        digits.iter().fold(0, |rest, digit| (rest * 10 + u64::from(digit - b'0')) % part_count)
    } else {
        let fingerprint = Sha256::digest(record.as_bytes());
        u64::from_be_bytes(*fingerprint.first_chunk().unwrap_or(&[0; 8])) % part_count
    };
    part as u16
}

impl Servers {
    /// The server that has a record: a number, a name, an address.
    pub fn server_of(&self, record: &str) -> Option<&str> {
        let part = ArchiveUnit::new(part_of(record).into());
        let has_it = |parts: &BTreeSet<u16>| {
            ArchiveClasses::new(PARTS, parts.clone()).is_ok_and(|parts| parts.keeps_unit(part))
        };
        self.0.iter().find(|(_, parts)| has_it(parts)).map(|(name, _)| name.as_str())
    }

    /// For servers that share their records already by `number % 2`, or by as many as they are: the first one has the numbers where this gives
    /// 0, the next one those where it gives 1. Nothing moves.
    pub fn start(&mut self, names: &[&str]) -> Result<Moves, String> {
        if !self.0.is_empty() {
            return Err("this list has servers already: add the next one".to_owned());
        }
        let count = names.len();
        if count == 0 || !usize::from(PARTS.get()).is_multiple_of(count) {
            return Err(format!(
                "{PARTS} parts do not follow `number % {count}`: change PARTS to a multiple of {count}"
            ));
        }
        for (rest, name) in names.iter().enumerate() {
            self.check_new_name(name)?;
            let parts = (0..PARTS.get()).filter(|part| usize::from(*part) % count == rest);
            self.0.insert((*name).to_owned(), parts.collect());
        }
        Ok(Moves::new())
    }

    fn check_new_name(&self, name: &str) -> Result<(), String> {
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err("the name of a server is one word".to_owned());
        }
        if self.0.contains_key(name) {
            return Err(format!("{name} is in the list already"));
        }
        Ok(())
    }

    /// The new server takes its share from those that have the most, and nothing moves between the others.
    pub fn add(&mut self, name: &str) -> Result<Moves, String> {
        self.check_new_name(name)?;
        if self.0.is_empty() {
            self.0.insert(name.to_owned(), (0..PARTS.get()).collect());
            return Ok(Moves::new());
        }
        let share = usize::from(PARTS.get()) / (self.0.len() + 1);
        if share == 0 {
            return Err(format!("{PARTS} servers at most: there is a part for each"));
        }
        let mut moves = Moves::new();
        for _ in 0..share {
            let richest = self.0.iter_mut().max_by_key(|(_, parts)| parts.len());
            let (from, parts) = richest.ok_or("there is no server")?;
            let part = parts.pop_last().ok_or("a server has no part")?;
            moves.entry((from.clone(), name.to_owned())).or_default().insert(part);
        }
        self.0.insert(name.to_owned(), moves.values().flatten().copied().collect());
        Ok(moves)
    }

    /// What it had goes to those that have the least.
    pub fn remove(&mut self, name: &str) -> Result<Moves, String> {
        if self.0.len() == 1 && self.0.contains_key(name) {
            return Err(format!("{name} is the last one, and has everything"));
        }
        let left = self.0.remove(name).ok_or_else(|| format!("{name} is not in the list"))?;
        let mut moves = Moves::new();
        for part in left {
            let poorest = self.0.iter_mut().min_by_key(|(_, parts)| parts.len());
            let (to, parts) = poorest.ok_or("there is no server")?;
            parts.insert(part);
            moves.entry((name.to_owned(), to.clone())).or_default().insert(part);
        }
        Ok(moves)
    }

    /// A line for each server: its name, and its parts as `60:0,1,2`.
    pub fn read(list: &Path) -> Result<Self, Box<dyn Error>> {
        let text = fs::read_to_string(list);
        let text = text.map_err(|error| format!("{}: {error}", list.display()))?;
        let mut servers = Self::default();
        for (number, line) in (1..).zip(text.lines()) {
            let in_line = |error: &str| format!("{}, line {number}: {error}", list.display());
            let (name, parts) = line.split_once(' ').ok_or_else(|| in_line("no parts"))?;
            let parts =
                ArchiveClasses::parse(parts).map_err(|error| in_line(&error.to_string()))?;
            if parts.class_count() != PARTS {
                return Err(in_line("the records are cut in another number of parts").into());
            }
            servers.0.insert(name.to_owned(), parts.kept().clone());
        }
        let mut parts: Vec<u16> = servers.0.values().flatten().copied().collect();
        parts.sort_unstable();
        if !parts.is_empty() && !parts.into_iter().eq(0..PARTS.get()) {
            return Err(format!("{}: each part must be there, and once", list.display()).into());
        }
        Ok(servers)
    }

    /// Reads the list, changes it and writes it. A list that is not there begins. Two people who do it at the same moment do it one after the
    /// other.
    pub fn change(
        list: &Path,
        change: impl FnOnce(&mut Self) -> Result<Moves, String>,
    ) -> Result<(Self, Moves), Box<dyn Error>> {
        let lock = with_ending(list, ".lock");
        let in_lock = |error| format!("{}: {error}", lock.display());
        let held = open_ours(&lock, OpenOptions::new().write(true)).map_err(in_lock)?;
        held.lock().map_err(in_lock)?; // until `held` goes, at the end
        remove_unfinished(list)?;
        let is_there = list.try_exists().map_err(|error| format!("{}: {error}", list.display()))?;
        let mut servers = if is_there { Self::read(list)? } else { Self::default() };
        let moves = change(&mut servers).map_err(|error| format!("{}: {error}", list.display()))?;
        let mut text = String::new();
        for (name, parts) in &servers.0 {
            let parts = ArchiveClasses::new(PARTS, parts.clone())?;
            text = text + name + " " + &parts.to_string() + "\n";
        }
        write_whole(list, text.as_bytes())?;
        Ok((servers, moves))
    }
}
