//! The old logs, shared between servers by the week that they are of. Each server applies the same rule alone.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use bitcoin2050_partial_archives::{ArchiveClasses, UnitSize};
use bitcoin2050_primitives::{Sha256, hex};

const ONE_WEEK: UnitSize = match NonZeroU32::new(7) {
    Some(days) => UnitSize::of_blocks(days),
    None => UnitSize::STANDARD,
};
/// What every server keeps, whatever its share.
pub const LAST_DAYS: u32 = 8;
/// A log goes once that many other servers have shown that they hold the same one, and that it is theirs to keep.
pub const COPIES_ELSEWHERE: usize = 2;
const READ_BYTES: usize = 64 * 1024;
const DATE_LETTERS: usize = 10;
/// What a log may be packed with.
const PACKED: [&str; 5] = [".gz", ".zst", ".bz2", ".xz", ".lz4"];

/// The logs that this server may delete: they are of the weeks of the others. A file that is not the log of a day is not looked at.
pub fn logs_of_others(
    folder: &Path,
    share: &ArchiveClasses,
    today: u32,
) -> Result<Vec<PathBuf>, String> {
    let named = |error: std::io::Error| format!("{}: {error}", folder.display());
    let mut logs = Vec::new();
    for entry in fs::read_dir(folder).map_err(named)? {
        let entry = entry.map_err(named)?;
        let Some(day) = entry.file_name().to_str().and_then(day_of) else {
            continue;
        };
        if !is_kept(day, share, today) && entry.file_type().map_err(named)?.is_file() {
            logs.push(entry.path());
        }
    }
    logs.sort();
    Ok(logs)
}

/// Names that `day_of` does not read, when none is read: how many files are there. A rule that looks at nothing says nothing, and looks as one that is at work.
pub fn count_without_a_day(folder: &Path) -> Result<usize, String> {
    let named = |error: std::io::Error| format!("{}: {error}", folder.display());
    let mut count = 0;
    for entry in fs::read_dir(folder).map_err(named)? {
        let entry = entry.map_err(named)?;
        if entry.file_name().to_str().and_then(day_of).is_some() {
            return Ok(0);
        }
        count += usize::from(entry.file_type().map_err(named)?.is_file());
    }
    Ok(count)
}

pub fn is_kept(day: u32, share: &ArchiveClasses, today: u32) -> bool {
    let is_recent = day + LAST_DAYS > today;
    is_recent || share.keeps_height(day, ONE_WEEK)
}

/// What a log holds. A name proves nothing: a full disk leaves logs that are cut, or empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub bytes: u64,
    pub fingerprint: String,
}

impl Content {
    pub fn of(log: &Path) -> io::Result<Self> {
        let (mut file, mut hasher) = (File::open(log)?, Sha256::new());
        let (mut buffer, mut bytes) = (vec![0; READ_BYTES], 0);
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                return Ok(Self { bytes, fingerprint: hex::encode(&hasher.finalize()) });
            }
            hasher.update(&buffer[..count]);
            bytes += count as u64;
        }
    }
}

impl fmt::Display for Content {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.bytes, self.fingerprint)
    }
}

/// What this server answers to another one that wants to delete these logs: a line for each that is here, and that its own share keeps.
/// It says nothing of those that it will delete itself: two servers never count on each other for the same log.
pub fn shown(folder: &Path, share: &ArchiveClasses, logs: &str) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    for log in logs.lines() {
        // The folder may have another name there: what is after the last slash is the log.
        let name = log.rsplit(['/', '\\']).next().unwrap_or(log);
        if !day_of(name).is_some_and(|day| share.keeps_height(day, ONE_WEEK)) {
            continue;
        }
        let here = folder.join(name);
        match Content::of(&here) {
            Ok(content) => lines.push(format!("{content} {name}")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", here.display())),
        }
    }
    Ok(lines)
}

/// What the other servers have shown: for each, its list, and the content of the logs that it keeps.
pub struct Others(pub Vec<(String, BTreeMap<String, Content>)>);

impl Others {
    pub fn read(lists: &[&str]) -> Result<Self, String> {
        let (mut others, mut files) = (Vec::new(), BTreeSet::new());
        for list in lists {
            let named = |error: io::Error| format!("{list}: {error}");
            // A slip in a script, and one server would count as two that have the log.
            if !files.insert(fs::canonicalize(list).map_err(named)?) {
                return Err(format!("{list}: given twice, and each list is another server"));
            }
            let mut logs = BTreeMap::new();
            for (number, line) in (1..).zip(fs::read_to_string(list).map_err(named)?.lines()) {
                let (content, name) = shown_in(line).ok_or_else(|| {
                    format!("{list}, line {number}: this is not what `keep-logs … show` says")
                })?;
                logs.insert(name, content);
            }
            others.push(((*list).to_owned(), logs));
        }
        Ok(Self(others))
    }

    /// How many of them keep the same log, to the last byte.
    pub fn count_of(&self, name: &str, content: &Content) -> usize {
        self.0.iter().filter(|(_, logs)| logs.get(name) == Some(content)).count()
    }

    /// Those that have another log under this name, with the size of theirs.
    pub fn who_differ(&self, name: &str, content: &Content) -> Vec<(&str, u64)> {
        let differing = self.0.iter().filter_map(|(list, logs)| {
            let theirs = logs.get(name).filter(|theirs| *theirs != content)?;
            Some((list.as_str(), theirs.bytes))
        });
        differing.collect()
    }
}

/// The content and the name that are on a line of `shown`.
fn shown_in(line: &str) -> Option<(Content, String)> {
    let mut words = line.splitn(3, ' ');
    let (bytes, fingerprint, name) = (words.next()?, words.next()?, words.next()?);
    let is_fingerprint = hex::decode(fingerprint).is_ok_and(|bytes| bytes.len() == 32);
    let content = Content { bytes: bytes.parse().ok()?, fingerprint: fingerprint.to_owned() };
    is_fingerprint.then(|| (content, name.to_owned()))
}

/// The day of a log, from its name: `2026-07-14.log`, `shop-2026-07-14.log.zst`. Nothing for `2026-07-14 wedding.jpg`.
pub fn day_of(name: &str) -> Option<u32> {
    let unpacked = PACKED.iter().find_map(|ending| name.strip_suffix(ending)).unwrap_or(name);
    let stem = unpacked.strip_suffix(".log")?;
    let date = stem.get(stem.len().checked_sub(DATE_LETTERS)?..)?;
    let is_apart =
        stem.len() == DATE_LETTERS || stem[..stem.len() - DATE_LETTERS].ends_with(['-', '_', '.']);
    let numbers: Option<Vec<u32>> = date.split('-').map(|number| number.parse().ok()).collect();
    match numbers?.as_slice() {
        &[year, month @ 1..=12, day @ 1..=31] if year >= 1970 && is_apart => {
            Some(day_number(year, month, day))
        }
        _ => None,
    }
}

/// Days are counted from the year 0, so that every server gives a week the same number.
pub fn day_number(year: u32, month: u32, day: u32) -> u32 {
    // The year starts in March: the day added every four years is then its last one.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days_before_the_month = (153 * month + 2) / 5;
    365 * year + year / 4 - year / 100 + year / 400 + days_before_the_month + day
}
