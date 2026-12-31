//! Takes compressed files from strangers, within limits: none fills the disk or the memory.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::hash_map::RandomState;
use std::fmt;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufWriter, ErrorKind, IntoInnerError, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bitcoin2050_zstd::stream::{read::Decoder, refusal_of};
use bitcoin2050_zstd::{DecodeError, DecoderLimits, LimitExceeded};

use crate::days::{date_and_time_of, seconds_now};
use crate::new_file::{Held, NewFile, hold, is_unfinished, named, remove_abandoned};

/// What one file may take on the disk once opened. 9 KB can open into 300 MB.
pub const MAX_OPENED_BYTES: u64 = 200_000_000;
/// What all of them may take together. Move them elsewhere, and there is room again.
const MAX_INBOX_BYTES: u64 = 10_000_000_000;
/// What opening one may take in memory: enough for the files that `zstd` writes up to level 19.
const MAX_WINDOW_BYTES: u64 = 8 << 20;
/// How many files the inbox takes: a million of one byte are worse for a disk than a large one.
pub const MAX_FILES: u64 = if cfg!(test) { 20 } else { 10_000 };
/// What goes to the disk at once.
const PIECE_BYTES: usize = 256 * 1024;
/// Keeps a second server out of the inbox.
const LOCK: &str = "lock";
/// A disk gives its room by blocks: the smallest file takes one.
pub const BLOCK_BYTES: u64 = 4_096;
/// When the inbox is full, we look again whether you have moved some files elsewhere, and not more often than this.
pub const TIME_BETWEEN_COUNTS: Duration = Duration::from_secs(1);

/// Why a file was not kept.
#[derive(Debug)]
pub enum Refusal {
    /// It would take too much room once opened.
    TooLarge,
    /// Opening it would take that many bytes of memory, whatever its size.
    NeedsMemory(u64),
    /// There is no room left for one more.
    InboxFull,
    /// It is no zstd file, or it was damaged.
    Damaged(DecodeError),
    /// The connection or the disk.
    Failed(io::Error),
}

/// The folder where the files go. One program holds it at a time.
pub struct Inbox {
    folder: PathBuf,
    used: Mutex<Used>,
    _lock: Held,
}

struct Used {
    /// By the files that were in the folder when we counted them, and by those that we kept since.
    kept: Room,
    counted_at: Instant,
    /// By those on their way, as far as they have come: what is announced takes no room.
    arriving: Room,
}

/// What some files take on the disk.
#[derive(Debug, Clone, Copy, Default)]
struct Room {
    files: u64,
    bytes: u64,
}

impl Inbox {
    pub fn open(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        let lock = hold(&folder.join(LOCK))?;
        remove_abandoned(folder)?;
        let kept = room_of_files_in(folder)?;
        let used = Used { kept, counted_at: Instant::now(), arriving: Room::default() };
        Ok(Self { folder: folder.to_owned(), used: Mutex::new(used), _lock: lock })
    }

    /// Opens the upload as it comes. What it held is in the folder at the end, whole, or not at all.
    pub fn receive(&self, upload: impl Read) -> Result<(PathBuf, u64), Refusal> {
        // The name is ours: one chosen by a stranger could lead out of the folder.
        let path = self.folder.join(new_name());
        let written = self.write_opened(upload, &path);
        written.map(|bytes| (path, bytes)).map_err(|error| match refusal_of(&error) {
            Some(DecodeError::Limit(LimitExceeded::Window { window_size_bytes, .. })) => {
                Refusal::NeedsMemory(*window_size_bytes)
            }
            Some(DecodeError::Limit(_)) => Refusal::TooLarge,
            Some(reason) => Refusal::Damaged(*reason),
            None if matches!(error.kind(), ErrorKind::QuotaExceeded | ErrorKind::StorageFull) => {
                Refusal::InboxFull
            }
            None => Refusal::Failed(error),
        })
    }

    fn write_opened(&self, upload: impl Read, path: &Path) -> io::Result<u64> {
        let limits = DecoderLimits::new(MAX_WINDOW_BYTES, MAX_OPENED_BYTES);
        let place = Place { inbox: self, room: Room::default() };
        let arriving = Arriving { file: NewFile::create_private(path)?, bytes: 0, place };
        let mut arriving = BufWriter::with_capacity(PIECE_BYTES, arriving);
        let bytes = io::copy(&mut Decoder::with_limits(upload, limits), &mut arriving)?;
        let Arriving { file, mut place, .. } =
            arriving.into_inner().map_err(IntoInnerError::into_error)?;
        place.make_room_for(bytes)?; // for a file of no byte, that asked for nothing yet
        file.keep()?;
        place.keep();
        Ok(bytes)
    }

    fn used(&self) -> MutexGuard<'_, Used> {
        self.used.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The room that a file on its way has taken. It is given back if the file does not come to its end.
struct Place<'inbox> {
    inbox: &'inbox Inbox,
    room: Room,
}

impl Place<'_> {
    /// When the file has that many bytes.
    fn make_room_for(&mut self, file_bytes: u64) -> io::Result<()> {
        let wanted = Room::of_a_file(file_bytes);
        let mut used = self.inbox.used();
        let others = used.arriving.without(self.room);
        let is_full = |used: &Used| used.kept.with(others).with(wanted).is_too_much();
        if is_full(&used) && used.counted_at.elapsed() >= TIME_BETWEEN_COUNTS {
            (used.kept, used.counted_at) = (room_of_files_in(&self.inbox.folder)?, Instant::now());
        }
        if is_full(&used) {
            return Err(ErrorKind::QuotaExceeded.into());
        }
        (used.arriving, self.room) = (others.with(wanted), wanted);
        Ok(())
    }

    fn keep(self) {
        let mut used = self.inbox.used();
        used.kept = used.kept.with(self.room);
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut used = self.inbox.used();
        used.arriving = used.arriving.without(self.room);
    }
}

impl Room {
    fn of_a_file(bytes: u64) -> Self {
        Self { files: 1, bytes: bytes.div_ceil(BLOCK_BYTES).max(1) * BLOCK_BYTES }
    }

    fn with(self, more: Self) -> Self {
        Self { files: self.files + more.files, bytes: self.bytes + more.bytes }
    }

    fn without(self, less: Self) -> Self {
        Self { files: self.files - less.files, bytes: self.bytes - less.bytes }
    }

    fn is_too_much(self) -> bool {
        self.files > MAX_FILES || self.bytes > MAX_INBOX_BYTES
    }
}

struct Arriving<'inbox> {
    file: NewFile,
    bytes: u64,
    place: Place<'inbox>,
}

impl Write for Arriving<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.place.make_room_for(self.bytes + bytes.len() as u64)?;
        self.file.write_all(bytes)?;
        self.bytes += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// `upload-2026-12-27-101502-5f3a9c0e7b21d846`: in the order of time, and never given twice, even once the first one was moved elsewhere.
fn new_name() -> String {
    let number = RandomState::new().build_hasher().finish();
    format!("upload-{}-{number:016x}", date_and_time_of(seconds_now()))
}

/// Of those that are whole, and not of the lock. One that goes meanwhile takes no room.
fn room_of_files_in(folder: &Path) -> io::Result<Room> {
    let mut room = Room::default();
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))?.flatten() {
        match fs::metadata(entry.path()) {
            Ok(file)
                if file.is_file() && !is_unfinished(&entry.path()) && entry.file_name() != LOCK =>
            {
                room = room.with(Room::of_a_file(file.len()));
            }
            _ => {}
        }
    }
    Ok(room)
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => formatter.write_str("this file takes too much room once opened"),
            Self::NeedsMemory(bytes) => write!(
                formatter,
                "opening this file takes {} MB of memory, and we give {}: compress it at level 19 or under, and without --long",
                bytes.div_ceil(1 << 20),
                MAX_WINDOW_BYTES >> 20,
            ),
            Self::InboxFull => formatter.write_str("there is no room left, come back later"),
            Self::Damaged(DecodeError::UnknownMagicNumber { .. }) => {
                formatter.write_str("this is not a zstd file")
            }
            Self::Damaged(reason) => write!(formatter, "this zstd file is not whole: {reason}"),
            Self::Failed(error) => write!(formatter, "the file was not kept: {error}"),
        }
    }
}
