//! Files that are there whole, or not at all, and that one program holds at a time.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, Permissions, TryLockError};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use crate::held_file;

/// The program that held it may be ending. And when a program starts another one, both hold its files for a moment, those that it lets go meanwhile too.
const TIME_TO_LET_GO: Duration = Duration::from_secs(1);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(10);
const UNFINISHED: &str = ".unfinished";
/// In the name of a file that is not finished: `prices.csv.0f3c5a7e9b1d2468.unfinished`.
const DIGITS: usize = 16;

/// Writes under another name, down to the disk, then gives the right one: whoever reads the file has the old one or the new one, after a
/// power cut too.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), String> {
    // Those who may not read the old one may not read the new one.
    let rights = fs::metadata(path).ok().map(|old| old.permissions());
    write_whole_with(path, bytes, rights)
}

/// The same, when you know the rights that the file must have: the old one may be gone.
pub fn write_whole_with(
    path: &Path,
    bytes: &[u8],
    rights: Option<Permissions>,
) -> Result<(), String> {
    let named = |error: io::Error| format!("{}: {error}", path.display());
    let (unfinished, mut file) = create_beside(path, rights).map_err(named)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let written = written
        .and_then(|()| held_file::rename(&unfinished, path))
        .and_then(|()| sync_folder_of(path));
    written.map_err(|error| {
        fs::remove_file(&unfinished).ok(); // it may have its name already: what matters is the first error
        named(error)
    })
}

/// A new file to write in before it takes the name `path`, and the name that it has until then. Nobody knows this one in advance: a link that somebody
/// put there would lead us to write over another file. It is held as long as you keep it open.
pub fn create_beside(path: &Path, rights: Option<Permissions>) -> io::Result<(PathBuf, File)> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if rights.is_some() {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600); // nobody opens it before it has its rights
    }
    loop {
        let digits = RandomState::new().build_hasher().finish();
        let unfinished = with_ending(path, &format!(".{digits:016x}{UNFINISHED}"));
        let file = options.open(&unfinished)?;
        file.lock().ok(); // some disks know no lock
        // Just before the lock, it may have been taken for one that a power cut left: we make another.
        if unfinished.try_exists()? {
            rights.map_or(Ok(()), |rights| file.set_permissions(rights))?;
            return Ok((unfinished, file));
        }
    }
}

/// Takes away what was left beside `path` when the power failed in the middle: a part of a file, under a name of its own. One that a program writes
/// now is held: it stays, and is an error.
pub fn remove_unfinished(path: &Path) -> Result<(), String> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    let folder = folder.unwrap_or(Path::new("."));
    let named = |error: io::Error| format!("{}: {error}", folder.display());
    for entry in fs::read_dir(folder).map_err(named)? {
        let entry = entry.map_err(named)?;
        if !is_unfinished(&entry.file_name().to_string_lossy(), path) {
            continue;
        }
        let left = File::open(entry.path()).map(|left| lock_in_time(&left));
        if matches!(left, Ok(Err(TryLockError::WouldBlock))) {
            return Err(format!("{}: another program is writing it", path.display()));
        }
        match fs::remove_file(entry.path()) {
            Err(error) if error.kind() == ErrorKind::NotFound => {} // it took its name meanwhile
            removed => removed.map_err(named)?,
        }
    }
    Ok(())
}

fn is_unfinished(name: &str, path: &Path) -> bool {
    let start = path.file_name().unwrap_or_default().to_string_lossy();
    let digits = name.strip_prefix(&*start).and_then(|rest| rest.strip_prefix('.'));
    let digits = digits.and_then(|rest| rest.strip_suffix(UNFINISHED));
    digits.is_some_and(|digits| {
        digits.len() == DIGITS && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    })
}

/// Gives a finished file its name. A file that has this name stays: it is never replaced.
pub fn take_name(unfinished: &Path, path: &Path) -> io::Result<()> {
    match fs::hard_link(unfinished, path) {
        Ok(()) => fs::remove_file(unfinished)?,
        Err(_) => rename_alone(unfinished, path)?,
    }
    sync_folder_of(path)
}

/// For a disk that knows no second name for a file, as most USB sticks. An empty file holds the name for us until ours takes its place: `fs::rename` alone
/// would say to two programs at once that it is done, and keep the last one.
pub fn rename_alone(from: &Path, to: &Path) -> io::Result<()> {
    File::create_new(to)?;
    held_file::rename(from, to).inspect_err(|_| {
        fs::remove_file(to).ok(); // the empty one
    })
}

/// A name that comes is on the disk once its folder is. Windows does it by itself.
pub fn sync_folder_of(path: &Path) -> io::Result<()> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    if cfg!(unix) { File::open(folder.unwrap_or(Path::new(".")))?.sync_all() } else { Ok(()) }
}

/// Holds a file that one program changes at a time. A second one is refused after a second, until this one ends or is killed. The lock is on a file
/// beside, `<path>.lock`, that stays empty: Windows lets nobody read a file that is locked.
pub fn hold(path: &Path) -> Result<File, String> {
    let lock = with_ending(path, ".lock");
    let in_lock = |error: io::Error| format!("{}: {error}", lock.display());
    let file = open_ours(&lock, OpenOptions::new().write(true)).map_err(in_lock)?;
    match lock_in_time(&file) {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => {
            Err(format!("{}: another program holds it", path.display()))
        }
        Err(TryLockError::Error(error)) => Err(in_lock(error)),
    }
}

/// Locks a file for this program alone. `WouldBlock` says that another one has it, and still has it after a second: before that, nobody knows.
pub fn lock_in_time(file: &File) -> Result<(), TryLockError> {
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Err(TryLockError::WouldBlock) if started.elapsed() < TIME_TO_LET_GO => {
                thread::sleep(TIME_BETWEEN_TRIES);
            }
            locked => return locked,
        }
    }
}

/// Opens a file of ours, or makes it. Everybody knows its name: somebody may put a link there, and we would write in a file of their choice.
pub fn open_ours(path: &Path, options: &OpenOptions) -> io::Result<File> {
    match options.clone().create_new(true).open(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if path.is_symlink() {
                return Err(io::Error::other("a link is in the place of this file"));
            }
            options.open(path)
        }
        new => new,
    }
}

/// `prices.csv.lock` for `prices.csv`. A folder may be written `prices/`: what is beside it is not in it.
pub fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(path.components().as_path());
    name.push(ending);
    PathBuf::from(name)
}
