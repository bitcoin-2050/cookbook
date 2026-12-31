//! A log that is compressed as it is written, and that can be read at any time.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bitcoin2050_zstd::CompressionLevel;
use bitcoin2050_zstd::stream::write::Encoder;

use crate::days::{date_and_time_of, seconds_now, today};

/// A part of the file ends at the first of these two. Everything before can be read, and survives a crash.
const LINES_PER_PART: u64 = 1_000;
const TIME_PER_PART: Duration = Duration::from_secs(10);
/// When the disk is late, that many lines wait in memory. After that, whoever writes waits.
const MOST_WAITING_LINES: usize = 10_000;

/// How Nginx writes a line end that somebody put in the middle of a line.
const LINE_END_INSIDE: &[u8] = br"\x0A";

/// Any number of threads write in it: share it in an `Arc`.
pub struct CompressedLog {
    lines: SyncSender<Waiting>,
    /// None once the log is closed.
    writer: Mutex<Option<JoinHandle<io::Result<()>>>>,
}

/// What waits for the thread that compresses.
enum Waiting {
    Line(Vec<u8>),
    /// Nothing comes after it.
    End,
}

impl CompressedLog {
    /// Starts a new file in this folder, and another one each day. A folder that cannot be, or where we may not write, is an error. A disk
    /// that is full is none: your server starts all the same, and the log once there is room.
    pub fn start(folder: &Path) -> io::Result<Self> {
        Self::with_time_per_part(folder, TIME_PER_PART)
    }

    pub fn with_time_per_part(folder: &Path, time_per_part: Duration) -> io::Result<Self> {
        let mut file = LogFile::new(folder, time_per_part);
        match file.file_of(today()) {
            Err(error) if !is_of_the_disk(&error) => return Err(error),
            Err(error) => file.lose_part(error),
            Ok(_) => {}
        }
        let (lines, waiting) = sync_channel(MOST_WAITING_LINES);
        // One thread compresses, so that a visitor of your site never waits for it.
        let writer = thread::spawn(move || file.write_all_of(&waiting));
        Ok(Self { lines, writer: Mutex::new(Some(writer)) })
    }

    /// Your server goes on whatever happens to the disk: when it is full, the lines are counted, and the log goes on once there is room.
    /// A line end inside the line, that a visitor sent perhaps, would begin another one, that says what they like: it is written `\x0A`.
    pub fn write_line(&self, line: impl AsRef<[u8]>) {
        let parts: Vec<&[u8]> = line.as_ref().split(|byte| *byte == b'\n').collect();
        // The other end is gone if its thread has stopped: `close` says so.
        self.lines.send(Waiting::Line(parts.join(LINE_END_INSIDE))).ok();
    }

    /// Writes what still waits. Without this call, up to ten seconds of lines are lost. An error says how many lines are missing at the end.
    /// Call it once your threads have ended: a line that comes after it is lost.
    pub fn close(&self) -> io::Result<()> {
        let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner).take();
        let Some(writer) = writer else {
            return Ok(()); // another thread has closed it
        };
        self.lines.send(Waiting::End).ok(); // or its thread has stopped, and says so
        writer.join().map_err(|_| io::Error::other("the thread of the log has stopped"))?
    }
}

/// The log of today, in a file made of parts that open alone, one after the other. The `zstd` program opens them as one.
pub(crate) struct LogFile {
    folder: PathBuf,
    time_per_part: Duration,
    /// None as long as the disk has no room for it.
    file: Option<DayFile>,
    part: Option<Part>,
    lines_in_part: u64,
    trouble: Option<Trouble>,
}

/// It goes to the disk in one piece when it ends: half of one could not be read, nor what follows it.
struct Part {
    day: u64,
    encoder: Encoder<'static, Vec<u8>>,
    ends_at: Instant,
}

/// The disk is full, or gone.
struct Trouble {
    error: io::Error,
    lost_lines: u64,
    try_again_at: Instant,
}

impl LogFile {
    pub(crate) fn new(folder: &Path, time_per_part: Duration) -> Self {
        Self {
            folder: folder.to_owned(),
            time_per_part,
            file: None,
            part: None,
            lines_in_part: 0,
            trouble: None,
        }
    }

    /// The file of this day, or a new one if the last one is of another day, or no longer as we left it.
    fn file_of(&mut self, day: u64) -> io::Result<&mut DayFile> {
        let file = match self.file.take() {
            Some(file) if file.day == day && file.can_go_on() => file,
            last => {
                last.map_or(Ok(()), DayFile::end)?;
                DayFile::create_in(&self.folder, day)?
            }
        };
        Ok(self.file.insert(file))
    }

    fn write_all_of(&mut self, lines: &Receiver<Waiting>) -> io::Result<()> {
        loop {
            // An empty part has no end: nothing is written while nobody comes.
            let line = match &self.part {
                None => lines.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(part) => {
                    lines.recv_timeout(part.ends_at.saturating_duration_since(Instant::now()))
                }
            };
            let outcome = match line {
                Ok(Waiting::Line(line)) => self.write_line(&line),
                Err(RecvTimeoutError::Timeout) => self.end_part(),
                Ok(Waiting::End) | Err(RecvTimeoutError::Disconnected) => return self.close(),
            };
            if let Err(error) = outcome {
                self.lose_part(error);
            }
        }
    }

    pub(crate) fn write_line(&mut self, line: &[u8]) -> io::Result<()> {
        let is_too_soon = |trouble: &&mut Trouble| Instant::now() < trouble.try_again_at;
        if let Some(trouble) = self.trouble.as_mut().filter(is_too_soon) {
            trouble.lost_lines += 1;
            return Ok(());
        }
        self.lines_in_part += 1;
        if self.part.is_none() {
            self.start_part()?;
        }
        if let Some(part) = &mut self.part {
            part.encoder.write_all(line)?;
            part.encoder.write_all(b"\n")?;
            if self.lines_in_part >= LINES_PER_PART || part.ends_at <= Instant::now() {
                self.end_part()?;
            }
        }
        Ok(())
    }

    fn start_part(&mut self) -> io::Result<()> {
        let day = today();
        self.file_of(day)?; // known now, and not in ten seconds
        let mut encoder = Encoder::new(Vec::new(), CompressionLevel::DEFAULT);
        if let Some(Trouble { error, lost_lines, .. }) = &self.trouble {
            writeln!(encoder, "{} missing here: {error}", lines_are(*lost_lines))?;
        }
        self.part = Some(Part { day, encoder, ends_at: Instant::now() + self.time_per_part });
        Ok(())
    }

    pub(crate) fn end_part(&mut self) -> io::Result<()> {
        if let Some(part) = self.part.take() {
            let bytes = part.encoder.finish()?;
            self.file_of(part.day)?.append(&bytes)?;
            (self.lines_in_part, self.trouble) = (0, None);
        }
        Ok(())
    }

    /// The next one is tried a little later.
    fn lose_part(&mut self, error: io::Error) {
        self.part = None;
        if self.trouble.is_none() {
            writeln!(io::stderr(), "the log has stopped, and goes on once it can: {error}").ok();
        }
        let lost_before = self.trouble.as_ref().map_or(0, |trouble| trouble.lost_lines);
        let lost_lines = lost_before + std::mem::take(&mut self.lines_in_part);
        let try_again_at = Instant::now() + self.time_per_part;
        self.trouble = Some(Trouble { error, lost_lines, try_again_at });
    }

    fn close(&mut self) -> io::Result<()> {
        let is_told = if self.trouble.is_some() && self.part.is_none() {
            self.start_part() // the last chance to say what is missing
        } else {
            Ok(())
        };
        if let Err(error) = is_told.and_then(|()| self.end_part()) {
            self.lose_part(error);
        }
        match &self.trouble {
            Some(Trouble { error, lost_lines, .. }) => {
                let missing = lines_are(*lost_lines);
                Err(io::Error::other(format!("{missing} missing at the end: {error}")))
            }
            None => self.file.take().map_or(Ok(()), DayFile::end),
        }
    }
}

/// The file of one day. There are only whole parts in it.
struct DayFile {
    day: u64,
    path: PathBuf,
    file: File,
    whole_bytes: u64,
}

impl DayFile {
    fn create_in(folder: &Path, day: u64) -> io::Result<Self> {
        let (path, file) = create_file_in(folder)?;
        Ok(Self { day, path, file, whole_bytes: 0 })
    }

    /// Somebody may empty it, as `logrotate` does with `copytruncate`: it goes on from its start. But if they took it away, nobody would read what
    /// follows, and if they cut it in the middle of a part, nobody could.
    fn can_go_on(&self) -> bool {
        let named = fs::metadata(&self.path).map(|metadata| metadata.len());
        let ours = self.file.metadata().map(|metadata| metadata.len());
        // Another file has this name when the two are not as long.
        matches!((named, ours), (Ok(named), Ok(ours)) if named == ours && (ours == self.whole_bytes || ours == 0))
    }

    /// `zstd` says of an empty file that its end is missing: one where nobody wrote anything does not stay.
    fn end(self) -> io::Result<()> {
        if self.file.metadata()?.len() > 0 {
            return self.file.sync_all();
        }
        if self.can_go_on() { fs::remove_file(&self.path) } else { Ok(()) }
    }

    fn append(&mut self, part: &[u8]) -> io::Result<()> {
        let start = self.file.seek(SeekFrom::End(0))?;
        if let Err(error) = self.file.write_all(part) {
            self.file.set_len(start).ok(); // if this fails too, `can_go_on` sees it
            return Err(error);
        }
        self.whole_bytes = start + part.len() as u64;
        Ok(())
    }
}

fn lines_are(count: u64) -> String {
    if count == 1 { "1 line is".to_owned() } else { format!("{count} lines are") }
}

/// These pass, or somebody makes room. The others are a mistake in the name of the folder or in its rights, to be seen at once.
fn is_of_the_disk(error: &io::Error) -> bool {
    use ErrorKind::{QuotaExceeded, ReadOnlyFilesystem, StorageFull};
    matches!(error.kind(), StorageFull | QuotaExceeded | ReadOnlyFilesystem)
}

/// `2026-12-26-030059.log.zst`, for the time when it starts: the names are in the order of the lines. A program that starts again never goes on
/// in the last file: what follows a part cut by a crash cannot be read.
fn create_file_in(folder: &Path) -> io::Result<(PathBuf, File)> {
    fs::create_dir_all(folder)?;
    let mut options = OpenOptions::new();
    // Always at its end, even if somebody empties it at this very moment. Windows lets nobody shorten a file that is opened so.
    options.write(true).append(cfg!(unix)).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o640); // a log says who came: not for everybody
    let mut second = seconds_now();
    loop {
        let path = folder.join(format!("{}.log.zst", date_and_time_of(second)));
        match options.open(&path) {
            // Started twice in the same second.
            Err(error) if error.kind() == ErrorKind::AlreadyExists => second += 1,
            created => return Ok((path, created?)),
        }
    }
}
