//! Files that are whole or not there, never written over another one, and errors that say which file.
//!
//! Until it is whole, a file has another name, and it is always a new one, with its rights from the start: whoever puts a file or a link of this
//! name there in advance reads nothing of what we write. We hold it, so that no other program takes it for what a power cut left.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::hash_map::RandomState;
use std::error::Error;
use std::ffi::OsStr;
use std::fmt::Display;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::Sha256;

use crate::held_file;

const PIECE_BYTES: usize = 1 << 16;
/// The end of the name of a file that is not whole yet, after a dot and sixteen digits that no other file has.
const BEING_WRITTEN: &str = ".being-written";
const DIGITS: usize = 16;
/// The end of the name of a folder that is not whole yet, after the name of the file that says so.
const FOLDER: &str = ".folder";
#[cfg(unix)]
const FOR_ITS_OWNER: u32 = 0o600;
const ANOTHER_WRITES: &str = "another program writes this file now";

/// Who may read a new file. A secret is for its owner alone; Windows gives a file the rights of its folder.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Readers {
    Everybody,
    OwnerOnly,
}

/// A file that we wrote. As long as you keep this, `refuse_if_held` refuses it to the other programs.
pub struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        // Closing is not enough: a program that another thread is starting has a copy of the file for an instant.
        self.0.unlock().ok();
    }
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| named(path, &error))
}

/// For a secret, `what` in the refusal: whoever reads it signs in your name. Windows gives a file the rights of its folder.
#[cfg_attr(not(unix), allow(clippy::unnecessary_wraps, reason = "nothing is refused there"))]
pub fn refuse_if_others_read(path: &Path, what: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        const THE_OTHERS: u32 = 0o077;
        let metadata = fs::metadata(path).map_err(|error| named(path, &error))?;
        let mode = std::os::unix::fs::PermissionsExt::mode(&metadata.permissions());
        if mode & THE_OTHERS != 0 {
            let advice = format!("others can read this {what}: chmod 600 {}", path.display());
            return Err(named(path, &advice));
        }
    }
    #[cfg(not(unix))]
    let _ = (path, what);
    Ok(())
}

/// The same for a file that somebody else sends, and that is small: one of a hundred gigabytes in its place does not fill the memory.
pub fn read_small(path: &Path, most_bytes: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let file = File::open(path).map_err(|error| named(path, &error))?;
    // One more, to tell a longer file from one of the right size.
    let start = file.take(most_bytes as u64 + 1).read_to_end(&mut bytes);
    start.map_err(|error| named(path, &error))?;
    Ok(bytes)
}

/// A file to read, that keeps why it could not be read to its end: whoever copies it would else accuse the file that is being written.
pub struct Source<'path> {
    path: &'path Path,
    file: File,
    failure: Option<String>,
}

impl<'path> Source<'path> {
    pub fn open(path: &'path Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| named(path, &error))?;
        Ok(Self { path, file, failure: None })
    }

    pub fn size_bytes(&self) -> Result<u64, String> {
        self.file
            .metadata()
            .map(|metadata| metadata.len())
            .map_err(|error| named(self.path, &error))
    }

    /// The true reason, when `error` is what the copy says.
    pub fn failure_or(self, error: String) -> String {
        self.failure.unwrap_or(error)
    }
}

impl Read for Source<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer).inspect_err(|error| {
            if error.kind() != ErrorKind::Interrupted {
                self.failure = Some(named(self.path, error));
            }
        })
    }
}

/// Writes a file that is not there yet. It has its name once it is whole, on the disk: a power cut leaves nothing of that name.
pub fn write_new(
    path: &Path,
    readers: Readers,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), String> {
    write_and_hold(path, readers, write).map(drop)
}

/// The same for the first of two files that go together: held until the second one is there.
pub fn write_and_hold(
    path: &Path,
    readers: Readers,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<Held, String> {
    refuse_if_there(path)?;
    remove_what_a_crash_left(path)?;
    let (unfinished, mut file) = begin(path, readers).map_err(|error| named(path, &error))?;
    let written = write(&mut file).and_then(|()| file.sync_all());
    let finished = written.map_err(|error| named(path, &error));
    let finished = finished.and_then(|()| give_name(&unfinished, path)).inspect_err(|_| {
        fs::remove_file(&unfinished).ok(); // it may be gone already: what matters is the first error
    });
    finished.map(|()| Held(file))
}

/// Whether another program holds this file. One that has ended holds nothing, however it ended, and `Held` lets go at once: nobody has to wait.
pub fn refuse_if_held(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|error| named(path, &error))?;
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => Err(named(path, &ANOTHER_WRITES)),
        _ => Ok(()), // some disks know no lock
    }
}

/// The same for a folder and what `fill` writes in it: whole, or not there. What a crash left has never served, and goes away.
pub fn write_new_folder(
    path: &Path,
    fill: impl FnOnce(&Path) -> Result<(), Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    refuse_if_there(path)?;
    remove_what_a_crash_left(path)?;
    // Nobody can hold a folder. So we hold an empty file beside it, whose name it has, with a word more.
    let (sign, _held) = begin(path, Readers::OwnerOnly).map_err(|error| named(path, &error))?;
    let unfinished = with_ending(&sign, FOLDER);
    let made = fs::create_dir(&unfinished).map_err(|error| named(path, &error).into());
    let finished = made
        .and_then(|()| fill(&unfinished))
        .and_then(|()| Ok(give_name_to_folder(&unfinished, path)?));
    if finished.is_err() {
        fs::remove_dir_all(&unfinished).ok(); // it may have its name already: what matters is the first error
    }
    fs::remove_file(&sign).ok(); // the next one removes it
    finished
}

/// Writes in the place of a file of ours. A power cut leaves the old one or the new one, never half of one. Hold a lock: two programs
/// must not do it at once.
pub fn replace(path: &Path, readers: Readers, bytes: &[u8]) -> io::Result<()> {
    let unfinished = with_ending(path, BEING_WRITTEN);
    let mut file = create_again(&unfinished, readers)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    held_file::rename(&unfinished, path)?;
    sync_folder_of(path)
}

/// A new file in the place of what a crash left. Hold a lock, as for `replace`.
pub fn create_again(path: &Path, readers: Readers) -> io::Result<File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => create_new(path, readers),
    }
}

/// The file whose lock says who may write.
pub fn open_lock(path: &Path) -> io::Result<File> {
    open_ours(path, OpenOptions::new().write(true))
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

#[cfg(unix)]
fn for_its_owner(options: &OpenOptions) -> OpenOptions {
    let mut private = options.clone();
    std::os::unix::fs::OpenOptionsExt::mode(&mut private, FOR_ITS_OWNER);
    private
}

/// Windows gives a new file the rights of its folder.
#[cfg(not(unix))]
fn for_its_owner(options: &OpenOptions) -> OpenOptions {
    options.clone()
}

/// The same for what its owner alone may read. One that was there, and that others could read, is closed to them.
pub fn open_ours_for_owner(path: &Path, options: &OpenOptions) -> io::Result<File> {
    let file = open_ours(path, &for_its_owner(options))?;
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(FOR_ITS_OWNER))?;
    Ok(file)
}

pub fn refuse_if_there(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(_) => {
            // The power may have gone just after the file had its name: its other name is then a second copy, of a secret perhaps.
            remove_what_a_crash_left(path).ok(); // one that a program writes now stays
            Err(named(path, &"there is a file of this name already: take another name"))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(named(path, &error)),
    }
}

/// A file that was not there, or an error: a link is not followed.
#[cfg_attr(not(unix), expect(unused_variables, reason = "the rights are those of the folder"))]
fn create_new(path: &Path, readers: Readers) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if readers == Readers::OwnerOnly {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, FOR_ITS_OWNER);
    }
    options.open(path)
}

/// Creates the file under a name that no other program has, and holds it: without its lock, it would look like what a crash left.
fn begin(path: &Path, readers: Readers) -> io::Result<(PathBuf, File)> {
    loop {
        let unfinished = unfinished_name(path);
        let file = create_new(&unfinished, readers)?;
        file.lock().ok(); // some disks know no lock: what a crash leaves there stays
        // Between these two lines, another program may have removed it, as if a crash had left it.
        if unfinished.try_exists()? {
            return Ok((unfinished, file));
        }
    }
}

/// `my.secret` gives `my.secret.0f3c5a7e9b1d2468.being-written`.
fn unfinished_name(path: &Path) -> PathBuf {
    let digits = RandomState::new().build_hasher().finish();
    with_ending(path, &format!(".{digits:016x}{BEING_WRITTEN}"))
}

/// What another program writes under this name now is held, and stays. The others were left by a power cut, or by a program that was stopped. Ours are gone
/// before we let them go: none of them is ever taken for the file of another program.
fn remove_what_a_crash_left(path: &Path) -> Result<(), String> {
    // Where we may write and not look, it stays, and is in nobody's way.
    let (Some(name), Ok(entries)) = (path.file_name(), fs::read_dir(folder_of(path))) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if !is_file || !is_unfinished(&entry.file_name(), name) {
            continue;
        }
        let Ok(left) = File::open(entry.path()) else { continue };
        match left.try_lock() {
            Ok(()) => {
                fs::remove_dir_all(with_ending(&entry.path(), FOLDER)).ok(); // there is one if it was a folder
                fs::remove_file(entry.path()).ok(); // the same for one that we may not remove
            }
            Err(TryLockError::WouldBlock) => return Err(named(path, &ANOTHER_WRITES)),
            Err(TryLockError::Error(_)) => {}
        }
    }
    Ok(())
}

fn is_unfinished(found: &OsStr, name: &OsStr) -> bool {
    let after = found.as_encoded_bytes().strip_prefix(name.as_encoded_bytes());
    match after.and_then(|after| after.strip_suffix(BEING_WRITTEN.as_bytes())) {
        Some([b'.', digits @ ..]) => {
            digits.len() == DIGITS && digits.iter().all(u8::is_ascii_hexdigit)
        }
        Some(between) => between.is_empty(),
        None => false,
    }
}

/// Another program may have finished the same file meanwhile: that one stays, where `fs::rename` alone would write over it.
fn give_name(unfinished: &Path, path: &Path) -> Result<(), String> {
    if fs::hard_link(unfinished, path).is_ok() {
        fs::remove_file(unfinished).ok(); // the file has its name, whatever becomes of the other one
    } else if let Err(error) = rename_alone(unfinished, path) {
        refuse_if_there(path)?;
        return Err(named(path, &error));
    }
    sync_folder_of(path).map_err(|error| named(path, &error))
}

/// For a disk that knows no second name for a file, as most USB keys. An empty file holds the name for us until ours takes its place: `fs::rename` alone
/// would say to two programs at once that it is done, and keep the last one.
pub fn rename_alone(from: &Path, to: &Path) -> io::Result<()> {
    create_new(to, Readers::OwnerOnly)?;
    held_file::rename(from, to).inspect_err(|_| {
        fs::remove_file(to).ok(); // the empty one
    })
}

/// The system never gives the name of a folder where there is something to another one.
fn give_name_to_folder(unfinished: &Path, path: &Path) -> Result<(), String> {
    if let Err(error) = fs::rename(unfinished, path) {
        refuse_if_there(path)?;
        return Err(named(path, &error));
    }
    sync_folder_of(path).map_err(|error| named(path, &error))
}

/// The new name must be on the disk too. Windows does it by itself.
pub fn sync_folder_of(path: &Path) -> io::Result<()> {
    if !cfg!(unix) {
        return Ok(());
    }
    match File::open(folder_of(path)) {
        // A folder where we may write and not look: the name is there, and nobody lets us do more.
        Err(error) if error.kind() == ErrorKind::PermissionDenied => Ok(()),
        folder => folder?.sync_all(),
    }
}

fn folder_of(path: &Path) -> &Path {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    folder.unwrap_or(Path::new("."))
}

/// `john.doe` and `.new` give `john.doe.new`: what follows a dot in the name stays. A folder may be written `john/`.
pub fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.components().as_path().as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// Copies piece by piece, whatever the size, and gives the length and the SHA-256 of what went by.
pub fn copy_and_hash(
    source: &mut impl Read,
    target: &mut impl Write,
) -> io::Result<(u64, [u8; 32])> {
    let mut hasher = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    let mut copied_bytes = 0;
    loop {
        let count = match source.read(&mut piece) {
            Ok(0) => return Ok((copied_bytes, hasher.finalize())),
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        hasher.update(&piece[..count]);
        target.write_all(&piece[..count])?;
        copied_bytes += count as u64;
    }
}

/// The length and the SHA-256 of a file.
pub fn hash_of(path: &Path) -> Result<(u64, [u8; 32]), String> {
    let hashed = File::open(path).and_then(|mut file| copy_and_hash(&mut file, &mut io::sink()));
    hashed.map_err(|error| named(path, &error))
}

pub fn named(path: &Path, error: &dyn Display) -> String {
    format!("{}: {error}", path.display())
}
