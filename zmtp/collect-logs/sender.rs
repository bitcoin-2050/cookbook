//! On the machine that has the log. Nothing is written here: the collector says how much it has, and we go on from there, through the
//! nights where the log is renamed or emptied and a new one begins.

#![allow(dead_code, reason = "who collects takes nothing of it")]

use std::cmp::Reverse;
use std::error::Error;
use std::fmt::Write as _;
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::SystemTime;
use std::time::{Duration, Instant};

use crate::collector::{Has, LARGEST_PIECE_BYTES, is_allowed_in_a_name};
use crate::link::{Line, Link, LinkError};

/// What a log becomes once it is compressed: the lines are no longer there to read.
const COMPRESSED: [&str; 5] = [".gz", ".zst", ".bz2", ".xz", ".zip"];
/// The collector does not have what it was just given, so many times: it asks for the same thing for ever.
const MOST_PIECES_IN_VAIN: u32 = 3;

/// A log, and how it is followed. Keep it from one call to the next.
pub struct Log {
    pub path: PathBuf,
    /// What the collector calls it: its whole path. Two logs of a machine never have the same.
    pub name: String,
    pub time_between_looks: Duration,
    /// Once a new log has begun, the server may still write in the old one: we go on when nothing has come there for so long. A log that is
    /// renamed while we look seems to be gone, too, and is not.
    pub time_for_the_last_lines: Duration,
    /// How the log began when we came, for a collector that has nothing yet: the first call may come after the log was renamed.
    beginning: Has,
    /// The file where we were at the last look.
    last_file: Option<Identity>,
    /// The one before, that was sent to its end, and its length then.
    left: Option<(Identity, u64)>,
}

impl Log {
    pub fn at(path: &Path) -> Result<Self, Box<dyn Error>> {
        if path.is_dir() {
            return Err(format!("{}: this is a folder: give one log", path.display()).into());
        }
        let (beginning, last_file) = match File::open(path) {
            Ok(mut file) => (Has::beginning_of(&mut file)?, Some(identity(&file)?)),
            Err(error) if error.kind() == ErrorKind::NotFound => (Has::default(), None),
            Err(error) => return Err(format!("{}: {error}", path.display()).into()),
        };
        Ok(Self {
            path: path.to_owned(),
            name: name_of(path)?,
            time_between_looks: Duration::from_secs(1),
            time_for_the_last_lines: Duration::from_secs(10),
            beginning,
            last_file,
            left: None,
        })
    }
}

/// Sends all that the log has and gains, until the line ends: it never comes back without an error. Says in `see` how much the
/// collector has, each time that it has everything.
pub fn send(
    line: &Line,
    address: &str,
    key_file: &Path,
    log: &mut Log,
    mut see: impl FnMut(u64),
) -> Result<(), Box<dyn Error>> {
    let link = line.call(address, key_file)?;
    let mut collector = Collector { link, name: log.name.clone(), has: Has::default(), in_vain: 0 };
    collector.offer(b"same file", b"")?;
    if let Some(stays) = what_stays_here(log, &collector.has)? {
        (line.report)(format!("{}: {stays}", log.path.display()));
    }
    let (mut said, mut new_since) = (None, None);
    loop {
        let mut here = Here::now(log, &collector.has)?;
        let piece = here.rest_of_the_current(&collector.has)?;
        if !piece.is_empty() {
            collector.offer(b"same file", &piece)?;
            new_since = None;
            continue;
        }
        if let Some(first_piece) = here.first_piece_of_the_next(log, &collector.has)? {
            let waited = new_since.get_or_insert_with(Instant::now).elapsed();
            if here.is_followed_by_several() || waited >= log.time_for_the_last_lines {
                if here.current.is_none() {
                    let older = here.files.iter().filter(|path| **path != log.path);
                    let older = stay_here(older.map(PathBuf::as_path));
                    let older = older.map_or(String::new(), |older| format!(", and {older}"));
                    let log = log.path.display();
                    (line.report)(format!(
                        "{log}: the one before is no longer here: on to this one{older}"
                    ));
                }
                log.left = here.current_and_its_length()?;
                collector.offer(b"next file", &first_piece)?;
                new_since = None;
                continue;
            }
        } else {
            new_since = None;
            let bytes = collector.has.bytes;
            if here.current.is_some() && said.replace(bytes) != Some(bytes) {
                see(bytes);
            }
        }
        let late = here.bytes_that_came_late(&mut log.left)?;
        if late > 0 {
            let log = log.path.display();
            (line.report)(format!(
                "{log}: {late} bytes came at the end of the old log too late to be sent"
            ));
        }
        thread::sleep(log.time_between_looks);
        collector.offer(b"same file", b"")?;
    }
}

struct Collector {
    link: Link,
    /// Of the log.
    name: String,
    has: Has,
    in_vain: u32,
}

impl Collector {
    /// Offers a piece that comes after what is there, and hears how much is there now. An empty piece only asks.
    fn offer(&mut self, what: &[u8], piece: &[u8]) -> Result<(), Box<dyn Error>> {
        self.link.say(&[what, self.name.as_bytes(), &self.has.bytes.to_le_bytes(), piece])?;
        let answer = self.link.hear()?.ok_or(LinkError::HungUp)?;
        let [bytes, fingerprint] = answer.as_slice() else {
            return Err(LinkError::NotTheOtherEnd.into());
        };
        let bytes = u64::from_le_bytes(bytes.as_slice().try_into()?);
        let before =
            std::mem::replace(&mut self.has, Has { bytes, fingerprint: fingerprint.clone() });
        if piece.is_empty() {
            return Ok(());
        }
        self.in_vain = if self.has == before { self.in_vain + 1 } else { 0 };
        if self.in_vain == MOST_PIECES_IN_VAIN {
            return Err(format!(
                "{}: the collector does not keep what it is given: look at its disk",
                self.name
            )
            .into());
        }
        Ok(())
    }
}

/// `var/log/nginx/access.log` for `/var/log/nginx/access.log`, `C/logs/access.log` for `C:\logs\access.log`.
fn name_of(log: &Path) -> Result<String, Box<dyn Error>> {
    let mut path = std::path::absolute(log)?;
    let goes_back = path.components().any(|part| part == Component::ParentDir);
    let folder_and_file = path.parent().zip(path.file_name()).filter(|_| goes_back);
    if let Some((folder, file)) = folder_and_file {
        // After a link, `..` leads elsewhere than it seems.
        let folder = fs::canonicalize(folder);
        path = folder.map_err(|error| format!("{}: {error}", log.display()))?.join(file);
    }
    let path = path.to_str().ok_or_else(|| format!("{}: not written in UTF-8", path.display()))?;
    let separators: &[char] = if cfg!(windows) { &['\\', '/', ':', '?'] } else { &['/'] };
    let parts = path.split(separators).filter(|part| !part.is_empty() && *part != ".");
    Ok(parts.map(allowed_everywhere).collect::<Vec<_>>().join("/"))
}

/// A letter that the disk of the collector could refuse is written as in the address of a web page: `%3A`.
fn allowed_everywhere(part: &str) -> String {
    let mut name = String::new();
    for letter in part.chars() {
        if letter != '%' && is_allowed_in_a_name(letter) {
            name.push(letter);
        } else {
            let mut bytes = [0; 4];
            for byte in letter.encode_utf8(&mut bytes).bytes() {
                let _ = write!(name, "%{byte:02X}"); // it never fails for a text
            }
        }
    }
    name
}

/// The files that are here at one moment. Since the last one, the log may have been renamed, or copied and emptied.
pub struct Here {
    log: PathBuf,
    files: Vec<PathBuf>,
    /// The one that the collector has the start of: the log, or what it was renamed to.
    current: Option<(usize, File)>,
}

impl Here {
    /// When several files begin alike, the current one is that of the last look, or else the newest.
    pub fn now(log: &mut Log, has: &Has) -> Result<Self, Box<dyn Error>> {
        if has.bytes == 0 {
            open(&log.path)?; // a path with a mistake in it is told, and not waited for
        }
        let files = versions(&log.path)?;
        let start = if has.bytes == 0 { &log.beginning } else { has };
        let mut current: Option<(usize, File)> = None;
        for (place, path) in files.iter().enumerate().rev() {
            let mut file = match File::open(path) {
                Err(error) if error.kind() == ErrorKind::NotFound => continue, // renamed a moment ago
                opened => opened.map_err(|error| format!("{}: {error}", path.display()))?,
            };
            if !start.is_start_of(&mut file)? {
                continue;
            }
            let is_the_last_one = Some(identity(&file)?) == log.last_file;
            if current.is_none() || is_the_last_one {
                current = Some((place, file));
            }
            if is_the_last_one {
                break;
            }
        }
        if let Some((_, file)) = &current {
            log.last_file = Some(identity(file)?);
        }
        Ok(Self { log: log.path.clone(), files, current })
    }

    /// What comes after the part that the collector has. The log may be emptied, and written again, at any moment: what is before the piece
    /// is compared again once the piece is read.
    pub fn rest_of_the_current(&mut self, has: &Has) -> std::io::Result<Vec<u8>> {
        let Some((_, file)) = &mut self.current else { return Ok(Vec::new()) };
        let piece = read_piece(file, has.bytes)?;
        Ok(if has.is_start_of(file)? { piece } else { Vec::new() })
    }

    /// The start of the file that was begun after the current one. The logs may be renamed between the look and the reading, and then another
    /// one comes first: it is still the next one after the reading, or this gives nothing until the next look.
    pub fn first_piece_of_the_next(
        &self,
        log: &mut Log,
        has: &Has,
    ) -> Result<Option<Vec<u8>>, Box<dyn Error>> {
        let Some(mut next) = self.next()? else { return Ok(None) };
        let first_piece = read_piece(&mut next, 0)?;
        let Some(still_next) = Self::now(log, has)?.next()? else { return Ok(None) };
        Ok((identity(&still_next)? == identity(&next)?).then_some(first_piece))
    }

    /// Once there is a line in it. Without the current one, only the log itself is sure to be new.
    fn next(&self) -> Result<Option<File>, Box<dyn Error>> {
        let first = self.current.as_ref().map_or(0, |(place, _)| place + 1);
        for path in &self.files[first..] {
            let is_new = self.current.is_some() || *path == self.log;
            if is_new && fs::metadata(path).is_ok_and(|file| file.len() > 0) {
                return Ok(Some(open(path)?));
            }
        }
        Ok(None)
    }

    fn current_and_its_length(&self) -> std::io::Result<Option<(Identity, u64)>> {
        let Some((_, file)) = &self.current else { return Ok(None) };
        Ok(Some((identity(file)?, file.metadata()?.len())))
    }

    /// What a server wrote in the log that we left, for hours sometimes: what the collector has cannot be opened in the middle, and nobody
    /// must believe that all is there.
    fn bytes_that_came_late(&self, left: &mut Option<(Identity, u64)>) -> std::io::Result<u64> {
        let (Some((old, length)), Some((place, _))) = (left, &self.current) else { return Ok(0) };
        for path in &self.files[..*place] {
            let Ok(file) = File::open(path) else { continue }; // renamed a moment ago
            let now = file.metadata()?.len();
            if identity(&file)? == *old && now > *length {
                return Ok(now - std::mem::replace(length, now));
            }
        }
        Ok(0)
    }

    /// The older ones where somebody wrote after the current one, but for the one that we sent to its end. The names may say one order and the
    /// disk another: they are not sent, and nobody must believe that all is there.
    fn older_ones_written_later(&self, log: &Log) -> std::io::Result<Vec<&Path>> {
        let Some((place, current)) = &self.current else { return Ok(Vec::new()) };
        let written = current.metadata()?.modified()?;
        let mut later = Vec::new();
        for path in &self.files[..*place] {
            let Ok(file) = File::open(path) else { continue }; // renamed a moment ago
            let this_one = identity(&file)?;
            let was_sent = log.left.is_some_and(|(left, _)| left == this_one);
            if !was_sent && file.metadata()?.modified()? > written {
                later.push(path.as_path());
            }
        }
        Ok(later)
    }

    /// Then nobody writes in the current one any more.
    fn is_followed_by_several(&self) -> bool {
        self.current.as_ref().is_some_and(|(place, _)| place + 2 < self.files.len())
    }
}

/// `.1`, `-20261227`, `.old`. After `.errors` or `-ssl`, it is another log, that has its own lines.
fn is_ending_of_an_older_one(rest: &str) -> bool {
    let after = rest.strip_prefix(['.', '-', '_']).unwrap_or_default();
    after.starts_with(|first: char| first.is_ascii_digit()) || ["old", "bak"].contains(&after)
}

/// A log of the days before.
struct Older {
    path: PathBuf,
    /// `1` for `access.log.1`: the largest is the oldest, unless the disk says that the numbers go up.
    number: Option<u16>,
    /// `20261227` for `access.log-20261227` or `access.log.2026-12-27`, and what may follow, an hour for example.
    date: Option<String>,
    /// Not every disk keeps it.
    created: Option<SystemTime>,
    modified: SystemTime,
}

impl Older {
    fn new(path: PathBuf, ending: &str, metadata: &Metadata) -> std::io::Result<Self> {
        let digits: String = ending.chars().filter(char::is_ascii_digit).collect();
        let date = Some(digits).filter(|digits| begins_with_a_date(digits));
        let number = ending[1..].parse().ok();
        let (created, modified) = (metadata.created().ok(), metadata.modified()?);
        Ok(Self { path, number, date, created, modified })
    }
}

/// The year first, then the month and the day: such dates are in order when their digits are.
fn begins_with_a_date(digits: &str) -> bool {
    let part = |from: usize, to: usize| digits.get(from..to).and_then(|part| part.parse().ok());
    let numbers: [Option<u32>; 3] = [part(0, 4), part(4, 6), part(6, 8)];
    matches!(numbers, [Some(1970..=2999), Some(1..=12), Some(1..=31)])
}

/// By their names, when all of them say it. A server may still write in the log of yesterday, for the end of a long download, after the first line of today:
/// the time of its last line would put it behind the others, and it would be sent a second time.
fn sort_from_the_oldest(older: &mut [Older]) {
    if older.iter().all(|one| one.number.is_some()) {
        older.sort_by_key(|one| Reverse(one.number));
        if numbers_go_up(older) {
            older.reverse();
        }
    } else if older.iter().all(|one| one.date.is_some()) {
        older.sort_by(|one, other| one.date.cmp(&other.date));
    } else {
        older.sort_by_key(|one| (one.modified, Reverse(one.number)));
    }
}

/// `logrotate` gives the 1 to the log of yesterday, and other programs give it to the first log that there was. Then the largest number was made last, and
/// written last. One of the two is not enough: a late line is written in an old log, and a folder that was copied to a new disk was made in any order.
fn numbers_go_up(from_the_largest: &[Older]) -> bool {
    let [largest, .., smallest] = from_the_largest else { return false };
    let made = largest.created.zip(smallest.created);
    made.is_some_and(|(largest, smallest)| largest > smallest)
        && largest.modified > smallest.modified
}

/// `access.log.2`, `access.log.1`, then `access.log`: the older ones, from the oldest, then the log itself.
pub fn versions(log: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let folder = log.parent().filter(|folder| !folder.as_os_str().is_empty());
    let name = log.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut older = Vec::new();
    for entry in fs::read_dir(folder.unwrap_or(Path::new(".")))? {
        let entry = entry?;
        let entry_name = entry.file_name().to_string_lossy().into_owned();
        let rest = entry_name.strip_prefix(&name).unwrap_or_default();
        if is_ending_of_an_older_one(rest)
            && !COMPRESSED.iter().any(|ending| rest.ends_with(ending))
        {
            // Under Windows, the list of the folder keeps the old time of a file that a server has open.
            let Ok(metadata) = fs::metadata(entry.path()) else { continue }; // renamed a moment ago
            older.push(Older::new(entry.path(), rest, &metadata)?);
        }
    }
    sort_from_the_oldest(&mut older);
    let older = older.into_iter().map(|one| one.path);
    Ok(older.chain([log.to_owned()]).filter(|path| path.is_file()).collect())
}

/// The old logs whose end may be missing at the collector: those of the days before, when it has nothing yet, and then those that were written after the one
/// where it is.
fn what_stays_here(log: &mut Log, has: &Has) -> Result<Option<String>, Box<dyn Error>> {
    if has.bytes == 0 {
        let versions = versions(&log.path)?;
        let older = versions.iter().filter(|path| **path != log.path).map(PathBuf::as_path);
        return Ok(stay_here(older)
            .map(|older| format!("nothing of it is there yet, and this begins with it: {older}")));
    }
    let here = Here::now(log, has)?;
    let later = stay_here(here.older_ones_written_later(log)?);
    let current = here.current.and_then(|(place, _)| here.files[place].file_name());
    let current = current.unwrap_or_default().display();
    Ok(later.map(|later| {
        format!("the collector goes on from {current}, and this was written after it: {later}")
    }))
}

/// `access.log.2, access.log.1 stay here`.
fn stay_here<'path>(logs: impl IntoIterator<Item = &'path Path>) -> Option<String> {
    let names: Vec<_> =
        logs.into_iter().filter_map(Path::file_name).map(|name| name.to_string_lossy()).collect();
    let stay = if names.len() == 1 { "stays" } else { "stay" };
    (!names.is_empty()).then(|| format!("{} {stay} here", names.join(", ")))
}

/// Its disk, and its number there: a file keeps them when it is renamed.
type Identity = (u64, u64);

#[cfg(unix)]
fn identity(file: &File) -> std::io::Result<Identity> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    Ok((metadata.dev(), metadata.ino()))
}

/// Not the moment when it was made: on a disk that has short names, a new log takes that of the one that had its name some seconds before.
#[cfg(windows)]
fn identity(file: &File) -> std::io::Result<Identity> {
    let seen = winapi_util::file::information(file)?;
    Ok((seen.volume_serial_number(), seen.file_index()))
}

fn open(path: &Path) -> Result<File, String> {
    File::open(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn read_piece(file: &mut File, position: u64) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(position))?;
    let mut piece = Vec::new();
    file.take(LARGEST_PIECE_BYTES as u64).read_to_end(&mut piece)?;
    Ok(piece)
}
