//! Old logs, compressed without a risk.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::hash_map::RandomState;
use std::fs::{self, File, Metadata};
use std::hash::BuildHasher;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use bitcoin2050_zstd::CompressionLevel;
use bitcoin2050_zstd::stream::{copy_encode, read::Decoder};

use crate::holders::{Holders, holders_of, is_held_alone};
use crate::new_file::{NewFile, is_unfinished, named, rename_to_free, with_ending};

use crate::held_file;

/// Four times slower than the usual level 3, and a few percent smaller: at night there is time.
const NIGHT_LEVEL: i32 = 9;
/// What `logrotate` and others compress already.
const PACKED_ENDINGS: [&str; 8] = ["zst", "gz", "bz2", "xz", "lz4", "zip", "br", "7z"];

/// Of the name that a log has for an instant: a dot, this many digits, and this ending.
const ASIDE_DIGITS: usize = 20;
const ASIDE_ENDING: &str = ".old";

pub struct Packed {
    pub path: PathBuf,
    pub bytes_before: u64,
    pub bytes_after: u64,
}

/// What to do with a log when the system does not show who has it open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfHidden {
    /// The error is of the kind `ResourceBusy`.
    LeaveIt,
    /// You know that no server writes in this folder.
    PackIt,
}

/// Compresses one log, and removes it. Until the last line the original is still there: a crash loses nothing. It gives nothing for a log
/// that a program has open: a server would go on writing in it once it is gone, and nobody would ever read those lines. Nor for one that
/// another round has packed since the folder was listed.
pub fn pack(log: &Path, if_hidden: IfHidden) -> io::Result<Option<Packed>> {
    let ready = match make_ready(log, if_hidden) {
        Err(_) if !log.try_exists()? => return Ok(None),
        ready => ready?,
    };
    let Some(Ready { metadata, path, copy }) = ready else {
        return Ok(None);
    };

    // Nobody finds it under this name, so nobody opens it any more. Whoever did just before is still seen, and so is what they wrote.
    let Some(aside) = SetAside::new(log)? else {
        return Ok(None); // last night's round was still running, and has ended first
    };
    // On Windows two rounds go on together: the other one may have found the log under this name, and take it at each of these steps.
    let is_free = unless_taken(is_open(&aside.path, if_hidden))? == Some(false);
    if !is_free || !is_still(&aside.path, &metadata) {
        return Ok(None);
    }
    if let Some(copy) = copy {
        let Some(()) = unless_taken(copy.keep())? else {
            return Ok(None);
        };
    }
    let removed = held_file::remove(&aside.path).map_err(|error| named(log, &error));
    let Some(()) = unless_taken(removed)? else {
        return Ok(None);
    };
    let bytes_after = fs::metadata(&path)?.len();
    Ok(Some(Packed { path, bytes_before: metadata.len(), bytes_after }))
}

/// Nothing when the log is no longer there, or when its copy is there already: another round has it, and there is nothing to do.
pub(crate) fn unless_taken<Done>(step: io::Result<Done>) -> io::Result<Option<Done>> {
    match step {
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::AlreadyExists) => {
            Ok(None)
        }
        step => step.map(Some),
    }
}

/// What is done while the log still has its name.
struct Ready {
    /// Of the log, when it was read.
    metadata: Metadata,
    path: PathBuf,
    /// None when a night that was cut short had made it.
    copy: Option<NewFile>,
}

fn make_ready(log: &Path, if_hidden: IfHidden) -> io::Result<Option<Ready>> {
    if is_open(log, if_hidden)? {
        return Ok(None);
    }
    let mut original = match File::open(log) {
        // Another round has it alone for an instant, to know who else has it open.
        Err(error) if is_held_alone(&error) => return Ok(None),
        opened => opened.map_err(|error| named(log, &error))?,
    };
    let metadata = original.metadata()?;
    let path = free_name(&first_name_of(log), &mut original)?;
    let copy = if path.exists() { None } else { Some(copy_of(log, &mut original, &path)?) };
    Ok(Some(Ready { metadata, path, copy }))
}

/// Compresses the log, then opens the copy and compares them.
fn copy_of(log: &Path, original: &mut File, path: &Path) -> io::Result<NewFile> {
    let metadata = original.metadata()?;
    let mut copy = NewFile::create_like(path, &metadata)?;
    let level = CompressionLevel::new(NIGHT_LEVEL).map_err(io::Error::other)?;
    copy_encode(&*original, &mut copy, level).map_err(|error| named(log, &error))?;
    copy.file().set_modified(metadata.modified()?)?; // so that the logs stay in order of time
    copy.file().rewind()?;
    if !opens_to(copy.file(), original)? {
        return Err(named(log, &io::Error::other("it changed while it was compressed")));
    }
    Ok(copy)
}

fn is_open(log: &Path, if_hidden: IfHidden) -> io::Result<bool> {
    match holders_of(log).map_err(|error| named(log, &error))? {
        Holders::Somebody => Ok(true),
        Holders::PerhapsHidden if if_hidden == IfHidden::LeaveIt => Err(named(
            log,
            &io::Error::new(
                ErrorKind::ResourceBusy,
                "a server may still have it open, and only the administrator sees that",
            ),
        )),
        Holders::Nobody | Holders::PerhapsHidden => Ok(false),
    }
}

/// A log that has another name for an instant. It takes its own again, unless it was removed. If the power fails before, the next night
/// finds it under the other one, `access.log.01234567890123456789.old`, and packs it as `access.log`.
pub(crate) struct SetAside<'log> {
    log: &'log Path,
    pub(crate) path: PathBuf,
}

impl<'log> SetAside<'log> {
    /// Nothing when the log is gone. In one step, so that of two rounds one alone has it.
    pub(crate) fn new(log: &'log Path) -> io::Result<Option<Self>> {
        let digits = RandomState::new().hash_one(log);
        let ending = format!(".{digits:0ASIDE_DIGITS$}{ASIDE_ENDING}");
        let path = with_ending(&first_name_of(log), &ending);
        match held_file::rename(log, &path) {
            Ok(()) => Ok(Some(Self { log, path })),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(named(log, &error)),
        }
    }
}

/// `access.log` for `access.log.01234567890123456789.old`: the copy that was made before the power failed is then known, and not made twice.
fn first_name_of(log: &Path) -> PathBuf {
    let name = log.file_name().unwrap_or_default().to_string_lossy();
    let aside = name.strip_suffix(ASIDE_ENDING).and_then(|name| name.rsplit_once('.'));
    let Some((first, digits)) = aside else {
        return log.to_owned();
    };
    let is_ours =
        digits.len() == ASIDE_DIGITS && digits.bytes().all(|digit| digit.is_ascii_digit());
    if is_ours { log.with_file_name(first) } else { log.to_owned() }
}

impl Drop for SetAside<'_> {
    fn drop(&mut self) {
        // A server that has begun another log meanwhile keeps the name.
        if self.path.exists() {
            rename_to_free(&self.path, self.log).ok();
        }
    }
}

/// `shop.log.zst`, or `shop.log.2.zst` when the last `shop.log` is there already. A copy of this very log, made by a night that was cut
/// short, will do. It has the same date: two nights that say `OK` and no more are two logs.
fn free_name(log: &Path, original: &mut File) -> io::Result<PathBuf> {
    let written = original.metadata()?.modified()?;
    let mut path = with_ending(log, ".zst");
    let mut number = 1;
    while path.try_exists()? {
        let copy = File::open(&path)?;
        // One that does not open is not a copy of this log.
        if copy.metadata()?.modified()? == written && opens_to(copy, original).unwrap_or(false) {
            break;
        }
        number += 1;
        path = with_ending(log, &format!(".{number}.zst"));
    }
    original.rewind()?;
    Ok(path)
}

/// Whether nobody wrote in the log since, nor put a new one in its place.
fn is_still(log: &Path, before: &Metadata) -> bool {
    fs::metadata(log)
        .is_ok_and(|now| now.len() == before.len() && now.modified().ok() == before.modified().ok())
}

/// Two rounds in one folder take each other's logs for old ones, and pack them twice: the second one waits here. The lock is on the folder itself, and
/// leaves nothing in it. Windows opens no folder in this way: there, two rounds go on together.
pub fn wait_for_the_other_round(folder: &Path) -> io::Result<Option<File>> {
    if cfg!(windows) {
        return Ok(None);
    }
    let held = File::open(folder).map_err(|error| named(folder, &error))?;
    held.lock().ok(); // some disks know no lock: there, two rounds go on together too
    Ok(Some(held))
}

/// The logs of a folder, last written before that time, without those already compressed.
pub fn old_logs(folder: &Path, written_before: SystemTime) -> io::Result<Vec<PathBuf>> {
    let mut logs = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file() || !is_log(&path) {
            continue; // a link is not followed: its log is somebody else's
        }
        match last_written(&path).map_err(|error| named(&path, &error))? {
            Some(written) if written < written_before => logs.push(path),
            _ => {}
        }
    }
    logs.sort();
    Ok(logs)
}

/// `None` when the log has gone: another round has just packed it. Asked of the file, and not of the list: under Windows, the list keeps the old time of
/// one that a server has open.
fn last_written(log: &Path) -> io::Result<Option<SystemTime>> {
    /// For an instant, Windows lets nobody look at a file that goes away. One that is refused for longer is not ours to read.
    const TIME_TO_GO: Duration = Duration::from_secs(1);
    let started = Instant::now();
    loop {
        match fs::metadata(log).and_then(|metadata| metadata.modified()) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error)
                if cfg!(windows)
                    && error.kind() == ErrorKind::PermissionDenied
                    && started.elapsed() < TIME_TO_GO =>
            {
                thread::sleep(Duration::from_millis(1));
            }
            written => return written.map(Some),
        }
    }
}

/// `access.log`, `error_log`, `shop.log.1`, `access.log-20261227`, `shop.log.old` or `syslog`: the word, then numbers, dates and `old`. The original
/// goes away, so `catalog.csv`, `log-viewer.js` and `change-log.txt` are none.
fn is_log(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let words = name.split(|letter: char| !letter.is_alphabetic());
    let mut from_the_end = words.rev().filter(|word| !matches!(*word, "" | "old"));
    let is_log = matches!(from_the_end.next(), Some("log" | "logs" | "syslog"));
    let ending = name.rsplit('.').next().unwrap_or_default();
    is_log && !PACKED_ENDINGS.contains(&ending) && !is_unfinished(path)
}

/// Whether the compressed file gives the original, byte for byte. It holds a little of each at a time.
fn opens_to(packed: impl Read, original: &mut File) -> io::Result<bool> {
    original.rewind()?;
    let mut opened = Decoder::new(packed);
    let mut expected = BufReader::new(original);
    loop {
        let (left, right) = (opened.fill_buf()?, expected.fill_buf()?);
        let count = left.len().min(right.len());
        if left.get(..count) != right.get(..count) {
            return Ok(false);
        }
        if count == 0 {
            return Ok(left.is_empty() && right.is_empty());
        }
        opened.consume(count);
        expected.consume(count);
    }
}
