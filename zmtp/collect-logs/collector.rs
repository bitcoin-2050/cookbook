//! On the machine that collects: a folder for each sender, and in it each of its logs, whole, under the path that it has there.

#![allow(dead_code, reason = "a sender takes a part of it")]

use std::collections::HashSet;
use std::error::Error;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::link::{Line, Link, Report};
use crate::whole_file::{hold, open_ours, write_whole};

pub const LARGEST_PIECE_BYTES: usize = 256 * 1024;
/// A piece, and the path of its log before it.
const LARGEST_MESSAGE_BYTES: usize = LARGEST_PIECE_BYTES + 16 * 1024;
const LONGEST_SILENCE: Duration = Duration::from_secs(30);
const LONGEST_DELAY: Duration = Duration::from_secs(60);
/// How much of two files is compared, at the start and before the end, to know whether one is the start of the other.
const COMPARED_BYTES: u64 = 1024;
/// Where the files of each log start. No machine has such a name.
const STARTS: &str = ".starts";
/// `%` stands for the letters that a disk refuses in a name.
const REFUSED_IN_A_NAME: &str = "\\/:*?\"<>|";

pub fn line(report: Report) -> Line {
    let (largest_bytes, longest_silence) = (LARGEST_MESSAGE_BYTES, LONGEST_SILENCE);
    let longest_delay = LONGEST_DELAY;
    Line { purpose: "collect-logs 1", largest_bytes, longest_silence, longest_delay, report }
}

/// Lets in the senders whose key is among `keys`, for ever.
pub fn serve(
    line: &Line,
    listener: &TcpListener,
    keys: &Path,
    folder: &Path,
) -> Result<(), Box<dyn Error>> {
    make_for_us_alone(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let held = hold(&folder.join("collector"))?;
    let logs = Logs { folder: folder.to_owned(), sent_now: Mutex::default(), _held: held };
    // Nobody writes in the logs of another machine: the folder has the name of the key.
    line.serve(listener, keys, move |machine, sender| logs.answer(machine, sender))
}

/// Many logs are not for everybody on the machine where they are written. A folder that is there already keeps its rights.
fn make_for_us_alone(folder: &Path) -> std::io::Result<()> {
    let mut options = fs::DirBuilder::new();
    options.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut options, 0o700);
    options.create(folder)
}

struct Logs {
    folder: PathBuf,
    /// The machine and the log of each sender that is here. Held while something is written.
    sent_now: Mutex<HashSet<PathBuf>>,
    _held: File,
}

impl Logs {
    /// One sender, that has one log.
    fn answer(&self, machine: &str, sender: &mut Link) -> Result<(), Box<dyn Error>> {
        let mut own_log: Option<OneSender<'_>> = None;
        while let Some(message) = sender.hear()? {
            let [what, name, position, piece] = message.as_slice() else {
                return Err("a sender gives a log, a position and a piece".into());
            };
            let log = match own_log.take().filter(|own_log| own_log.log.name.as_bytes() == name) {
                Some(own_log) => own_log,
                None => {
                    self.begin(Collected::named(&self.folder, machine, str::from_utf8(name)?)?)?
                }
            };
            let position = u64::from_le_bytes(position.as_slice().try_into()?);
            let has = {
                let _held = self.sent_now()?;
                log.log.take(what, position, piece)?;
                log.log.has()?
            };
            own_log = Some(log);
            sender.say(&[&has.bytes.to_le_bytes(), &has.fingerprint])?;
        }
        Ok(())
    }

    /// Two machines with the same key, or a sender that was started twice: their lines do not mix.
    fn begin(&self, log: Collected) -> Result<OneSender<'_>, Box<dyn Error>> {
        if !self.sent_now()?.insert(log.log.clone()) {
            let name = &log.name;
            return Err(format!("{name}: another sender with this key sends it already").into());
        }
        Ok(OneSender { logs: self, log })
    }

    fn sent_now(&self) -> Result<MutexGuard<'_, HashSet<PathBuf>>, &'static str> {
        self.sent_now.lock().map_err(|_| "a thread stopped")
    }
}

/// A log, until its sender leaves.
struct OneSender<'logs> {
    logs: &'logs Logs,
    log: Collected,
}

impl Drop for OneSender<'_> {
    fn drop(&mut self) {
        if let Ok(mut sent_now) = self.logs.sent_now() {
            sent_now.remove(&self.log.log);
        }
    }
}

/// How much of a log is there, and the fingerprint of its two ends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Has {
    pub bytes: u64,
    pub fingerprint: Vec<u8>,
}

impl Has {
    /// The first lines of a file.
    pub fn beginning_of(file: &mut File) -> std::io::Result<Self> {
        Self::between(file, 0, file.metadata()?.len().min(COMPARED_BYTES))
    }

    fn between(file: &mut File, start: u64, end: u64) -> std::io::Result<Self> {
        Ok(Self { bytes: end - start, fingerprint: fingerprint(file, start, end)? })
    }

    /// Whether this file begins with all that is there.
    pub fn is_start_of(&self, file: &mut File) -> std::io::Result<bool> {
        let bytes = self.bytes;
        if bytes == 0 || file.metadata()?.len() < bytes {
            return Ok(bytes == 0);
        }
        Ok(fingerprint(file, 0, bytes)? == self.fingerprint)
    }
}

/// One log. The sender starts a new file every night, and all of them follow one another in this one.
struct Collected {
    /// As the sender calls it: `var/log/nginx/access.log`.
    name: String,
    log: PathBuf,
    /// Whose log this is, and where its files start.
    starts: PathBuf,
}

/// Where the last file of the sender starts, and the one before.
#[derive(Debug, Default, Clone, Copy)]
struct Starts {
    before: u64,
    last: u64,
}

impl Starts {
    /// A start that nothing follows does not count: the power went before the first piece.
    fn before(self, end: u64) -> u64 {
        if self.last < end { self.last } else { self.before.min(end) }
    }
}

impl Collected {
    fn named(folder: &Path, machine: &str, name: &str) -> Result<Self, Box<dyn Error>> {
        if !name.split('/').all(is_a_part_of_a_name) {
            return Err(format!("{name:?}: this path would leave the folder").into());
        }
        Ok(Self {
            name: name.to_owned(),
            log: folder.join(machine).join(name),
            starts: folder.join(STARTS).join(machine).join(name),
        })
    }

    /// Adds a piece that comes right after what is there. Any other one is left out: the answer says where we are.
    fn take(&self, what: &[u8], position: u64, piece: &[u8]) -> Result<(), Box<dyn Error>> {
        let (known, end) = (self.starts()?, self.end()?);
        let start = known.unwrap_or_default().before(end);
        if piece.is_empty() || start.checked_add(position) != Some(end) {
            return Ok(());
        }
        let last = if what == b"next file" { end } else { start };
        // What was noted must still say, once this piece is there, where its file starts. After a cut of power between a note and its piece, or once the log was
        // taken away, it does not: we would ask for the same piece for ever, and write it each time.
        let after = end + piece.len() as u64;
        if known.is_none_or(|known| known.before(after) != last) {
            self.write_starts(Starts { before: start, last })?;
        }
        self.add(piece).map_err(|error| format!("{}: {error}", self.log.display()))?;
        Ok(())
    }

    fn add(&self, piece: &[u8]) -> std::io::Result<()> {
        fs::create_dir_all(self.log.parent().unwrap_or(Path::new(".")))?;
        let mut log = open_ours(&self.log, File::options().append(true))?;
        log.write_all(piece)?;
        log.sync_data()
    }

    fn has(&self) -> Result<Has, Box<dyn Error>> {
        let end = self.end()?;
        let start = self.starts()?.unwrap_or_default().before(end);
        if start == end {
            return Ok(Has::default());
        }
        Ok(Has::between(&mut File::open(&self.log)?, start, end)?)
    }

    fn end(&self) -> std::io::Result<u64> {
        match fs::metadata(&self.log) {
            Ok(log) => Ok(log.len()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error),
        }
    }

    /// None for a log that begins. The disk of a Mac or of Windows has one place for `Access.log` and `access.log`: the second one is
    /// refused, and does not go into the first.
    fn starts(&self) -> Result<Option<Starts>, Box<dyn Error>> {
        let place = self.starts.display();
        let text = match fs::read_to_string(&self.starts) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{place}: {error}").into()),
        };
        let damaged = || format!("{place}: a name and two numbers are expected");
        let (name, starts) = text.split_once('\n').ok_or_else(damaged)?;
        if name != self.name {
            return Err(format!("{}: here is already the log {name}", self.log.display()).into());
        }
        let (before, last) = starts.split_once(' ').ok_or_else(damaged)?;
        let starts = Starts { before: before.parse()?, last: last.parse()? };
        // The log was packed, renamed, emptied or removed since: what is there now is another one, that begins.
        Ok((starts.before <= self.end()?).then_some(starts))
    }

    fn write_starts(&self, Starts { before, last }: Starts) -> Result<(), Box<dyn Error>> {
        let folder = self.starts.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        Ok(write_whole(&self.starts, format!("{}\n{before} {last}", self.name).as_bytes())?)
    }
}

/// It comes from outside: `..` in it would leave the folder.
fn is_a_part_of_a_name(part: &str) -> bool {
    !matches!(part, "" | "." | "..") && part.chars().all(is_allowed_in_a_name)
}

pub fn is_allowed_in_a_name(letter: char) -> bool {
    !letter.is_control() && !REFUSED_IN_A_NAME.contains(letter)
}

/// That of the first kilobyte since `start` and of the last one before `end`. The last one alone may be the same in two logs: the same long
/// error, at the same place.
fn fingerprint(file: &mut File, start: u64, end: u64) -> std::io::Result<Vec<u8>> {
    let mut hasher = Sha256::new();
    for from in [start, end.saturating_sub(COMPARED_BYTES).max(start)] {
        file.seek(SeekFrom::Start(from))?;
        let mut compared = Vec::new();
        file.take(COMPARED_BYTES.min(end - from)).read_to_end(&mut compared)?;
        hasher.update(&compared);
    }
    Ok(hasher.finalize().to_vec())
}
