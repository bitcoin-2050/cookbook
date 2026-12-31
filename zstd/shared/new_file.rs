//! A file that has its name only once it is whole on the disk, and that never takes the place of another.
//!
//! Until then it is `<name>.<sixteen digits>.unfinished`, a name that no other program has: two that write the same file at the same
//! moment do not mix their halves.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::held_file;

const UNFINISHED: &str = ".unfinished";
const DIGITS: usize = 16;

/// Dropped before `keep`, it leaves nothing: an error in the middle needs no cleaning.
#[derive(Debug)]
pub struct NewFile {
    name: PathBuf,
    unfinished: PathBuf,
    file: File,
}

impl NewFile {
    pub fn create(name: &Path) -> io::Result<Self> {
        Self::open(name, OpenOptions::new())
    }

    /// For a secret: nobody else on this computer reads it.
    pub fn create_private(name: &Path) -> io::Result<Self> {
        Self::open(name, private())
    }

    /// For another form of a file: those who may read the original may read it, and nobody else.
    pub fn create_like(name: &Path, original: &Metadata) -> io::Result<Self> {
        Self::create_private(name)?.with_rights_of(original)
    }

    /// The same for a file that is written again and again: end it with `replace`.
    pub fn again(name: &Path, original: &Metadata) -> io::Result<Self> {
        Self::open_beside(name, private())?.with_rights_of(original)
    }

    /// For the next version of a file that is ours, with its rights, or for the first one. End it with `replace` too.
    pub fn in_place_of(name: &Path) -> io::Result<Self> {
        match own_file(name)? {
            Some(original) => Self::again(name, &original),
            None => Self::open_beside(name, OpenOptions::new()),
        }
    }

    fn with_rights_of(self, original: &Metadata) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, fchown};
            // Only the administrator may give a file to somebody else. For the others, it is theirs already.
            fchown(&self.file, Some(original.uid()), Some(original.gid())).ok();
        }
        let given = self.file.set_permissions(original.permissions());
        given.map_err(|error| named(&self.name, &error))?;
        Ok(self)
    }

    fn open(name: &Path, options: OpenOptions) -> io::Result<Self> {
        // Known now rather than after an hour of work. `keep` looks again.
        if name.try_exists().map_err(|error| named(name, &error))? {
            return Err(named(name, &io::Error::from(ErrorKind::AlreadyExists)));
        }
        Self::open_beside(name, options)
    }

    fn open_beside(name: &Path, mut options: OpenOptions) -> io::Result<Self> {
        options.read(true).write(true).create_new(true);
        loop {
            let unfinished = unfinished_name(name);
            let file = options.open(&unfinished).map_err(|error| named(name, &error))?;
            // Some disks know no lock. It only tells `remove_abandoned` that somebody still writes here.
            file.lock().ok();
            // Just before the lock, it may have been taken for an abandoned one: another is made.
            if unfinished.try_exists().map_err(|error| named(name, &error))? {
                return Ok(Self { name: name.to_owned(), unfinished, file });
            }
        }
    }

    /// For a file whose name is known at the end alone, the SHA-256 of its content for example.
    pub fn set_name(&mut self, name: &Path) {
        name.clone_into(&mut self.name);
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    /// Gives the file its name. If another one took this name meanwhile, that one stays, and this is an error.
    pub fn keep(self) -> io::Result<()> {
        let written = self.file.sync_all().map_err(|error| named(&self.name, &error));
        written.and_then(|()| rename_to_free(&self.unfinished, &self.name))
    }

    /// Takes the place of the file of this name, in one step: for what is written again and again.
    pub fn replace(self) -> io::Result<()> {
        let name = self.name.clone();
        self.replace_soon()?;
        sync_folder_of(&name).map_err(|error| named(&name, &error))
    }

    /// The same three times faster, for one of a thousand files that you can make again: after a power cut, this name may still show the file of
    /// before. It never shows half of one.
    pub fn replace_soon(self) -> io::Result<()> {
        let replaced =
            self.file.sync_all().and_then(|()| held_file::rename(&self.unfinished, &self.name));
        replaced.map_err(|error| named(&self.name, &error))
    }
}

impl Write for NewFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // "No space left on device" alone does not say where.
        self.file.write(bytes).map_err(|error| named(&self.name, &error))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Drop for NewFile {
    fn drop(&mut self) {
        fs::remove_file(&self.unfinished).ok(); // it is no longer there once it took its name
    }
}

/// Gives another name to a file. If something has this name, it stays, and this is an error: `fs::rename` would write over it.
pub fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    let renamed = match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        Err(_) => rename_alone(from, to),
    };
    renamed.and_then(|()| sync_folder_of(to)).map_err(|error| named(to, &error))
}

/// For a disk that knows no second name for a file, as most USB keys. An empty file holds the name for us until ours takes its place: `fs::rename` alone
/// would say to two programs at once that it is done, and keep the last one.
pub fn rename_alone(from: &Path, to: &Path) -> io::Result<()> {
    File::create_new(to)?;
    held_file::rename(from, to).inspect_err(|_| {
        fs::remove_file(to).ok(); // the empty one
    })
}

/// A name is on the disk once its folder is: without this, a power cut just after may take it away, and what was removed because it was
/// there is lost too. No test sees it, since only a true cut would. Windows does it by itself.
fn sync_folder_of(path: &Path) -> io::Result<()> {
    if !cfg!(unix) {
        return Ok(());
    }
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    match File::open(folder.unwrap_or(Path::new("."))) {
        // A folder where we may write and not look: the name is there, and nobody lets us do more.
        Err(error) if error.kind() == ErrorKind::PermissionDenied => Ok(()),
        folder => folder?.sync_all(),
    }
}

/// For a secret, `what` in the refusal: `cp` or an editor may have opened it to all. Windows gives a file the rights of its folder.
#[cfg_attr(not(unix), expect(clippy::unnecessary_wraps, reason = "nothing is refused there"))]
pub fn refuse_if_others_read(path: &Path, what: &str) -> io::Result<()> {
    #[cfg(unix)]
    {
        const THE_OTHERS: u32 = 0o077;
        let metadata = fs::metadata(path).map_err(|error| named(path, &error))?;
        if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & THE_OTHERS != 0 {
            let words = format!("others can read this {what}: chmod 600 {}", path.display());
            return Err(named(path, &io::Error::other(words)));
        }
    }
    #[cfg(not(unix))]
    let _ = (path, what);
    Ok(())
}

/// Nobody else on this computer reads the file.
fn private() -> OpenOptions {
    #[cfg_attr(
        not(unix),
        allow(unused_mut, reason = "Windows gives a file the rights of its folder")
    )]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn unfinished_name(name: &Path) -> PathBuf {
    let number = RandomState::new().build_hasher().finish();
    with_ending(name, &format!(".{number:016x}{UNFINISHED}"))
}

/// The same for a folder. What you put in it is not forced down to the disk: if the power fails just after, start again.
#[derive(Debug)]
pub struct NewFolder {
    name: PathBuf,
    unfinished: PathBuf,
}

impl NewFolder {
    pub fn create(name: &Path) -> io::Result<Self> {
        if name.try_exists().map_err(|error| named(name, &error))? {
            return Err(named(name, &io::Error::from(ErrorKind::AlreadyExists)));
        }
        let unfinished = unfinished_name(name);
        fs::create_dir(&unfinished).map_err(|error| named(name, &error))?;
        Ok(Self { name: name.to_owned(), unfinished })
    }

    /// Where to write until `keep`.
    pub fn path(&self) -> &Path {
        &self.unfinished
    }

    pub fn keep(self) -> io::Result<()> {
        let renamed = held_file::rename(&self.unfinished, &self.name);
        let renamed = renamed.and_then(|()| sync_folder_of(&self.name));
        renamed.map_err(|error| named(&self.name, &error))
    }
}

impl Drop for NewFolder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.unfinished).ok(); // it is no longer there once it took its name
    }
}

/// For what two programs must not do at once. As long as you keep what it gives, nobody else gets it: a program that stops, however it
/// stops, lets it go. `ErrorKind::WouldBlock` says that another one has it, and nothing else does: `Held` lets go at once, and nobody has to wait.
pub fn hold(lock: &Path) -> io::Result<Held> {
    let file = open_lock(lock)?;
    let held = file.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => {
            io::Error::new(ErrorKind::WouldBlock, "another program is at work here")
        }
        TryLockError::Error(error) => error, // some disks know no lock
    });
    held.map_err(|error| named(lock, &error))?;
    Ok(Held(file))
}

/// The same, for who would rather wait for its turn.
pub fn wait_for(lock: &Path) -> io::Result<Held> {
    let file = open_lock(lock)?;
    file.lock().map_err(|error| named(lock, &error))?;
    Ok(Held(file))
}

/// A lock is a file of its own, empty, that stays: Windows lets nobody read a file that is locked.
fn open_lock(lock: &Path) -> io::Result<File> {
    loop {
        // `create` would follow a link, and make a file where it leads. `create_new` never does.
        let file = match own_file(lock)? {
            Some(_) => OpenOptions::new().write(true).open(lock),
            None => OpenOptions::new().write(true).create_new(true).open(lock),
        };
        match file {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {} // another program has just made it
            file => return file.map_err(|error| named(lock, &error)),
        }
    }
}

/// What is there under a name of ours, that everybody knows in advance, or nothing. Whoever may write in the same folder may put a link there: we would
/// write in a file of their choice, with rights that they do not have.
pub fn own_file(name: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(name) {
        Ok(there) if there.is_file() => Ok(Some(there)),
        Ok(_) => {
            Err(named(name, &io::Error::other("a link, or a folder, is in the place of our file")))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(named(name, &error)),
    }
}

#[derive(Debug)]
pub struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        // Closing is not enough: a program that another thread is starting has a copy of the file for an instant.
        self.0.unlock().ok();
    }
}

/// Removes what a power cut left in a folder. What another program is writing now is locked, and stays, and so does a file of yours, whatever its
/// name says of it. One that seems to be locked, and is not, stays until the next time.
pub fn remove_abandoned(folder: &Path) -> io::Result<()> {
    remove_abandoned_of("", folder)
}

/// The same, for the files whose name starts so. In a folder that several computers share, none sees the locks of the others: each removes its own alone.
pub fn remove_abandoned_of(start: &str, folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let entry = entry.map_err(|error| named(folder, &error))?;
        if !entry.file_name().as_encoded_bytes().starts_with(start.as_bytes()) {
            continue;
        }
        let path = entry.path();
        // Ours are files. A pipe of this name would keep us waiting for ever.
        if !is_unfinished(&path) || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        // Whoever began it meanwhile waits for our lock, then sees that it is gone.
        let abandoned = File::open(&path).ok().filter(|file| file.try_lock().is_ok());
        if abandoned.is_some() {
            match fs::remove_file(&path) {
                Err(error) if error.kind() == ErrorKind::NotFound => {} // it took its name meanwhile
                removed => removed.map_err(|error| named(&path, &error))?,
            }
        }
    }
    Ok(())
}

/// Whether what will be written there is part of this folder, by whatever name or link one gets there. It need not exist yet.
pub fn is_inside(path: &Path, folder: &Path) -> io::Result<bool> {
    let folder = folder.canonicalize().map_err(|error| named(folder, &error))?;
    let path = std::path::absolute(path).map_err(|error| named(path, &error))?;
    let place = path.ancestors().find_map(|place| place.canonicalize().ok());
    Ok(place.is_some_and(|place| place.starts_with(folder)))
}

/// Whether this is a name that `NewFile` gives until the file is whole: `report.0f3c5a7e9b1d2468.unfinished`. Your `notes.unfinished` is not one.
pub fn is_unfinished(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().as_encoded_bytes();
    let name = name.strip_suffix(UNFINISHED.as_bytes()).unwrap_or_default();
    let digits = name.rsplit(|&letter| letter == b'.').next().unwrap_or_default();
    let is_digit = |letter: &u8| matches!(letter, b'0'..=b'9' | b'a'..=b'f');
    digits.len() == DIGITS && digits.len() < name.len() && digits.iter().all(is_digit)
}

/// `shop.log` and `.zst` give `shop.log.zst`. `Path::with_extension` would take `.log` away.
pub fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(ending);
    PathBuf::from(name)
}

/// The same error, with the name of the file in front, once.
pub fn named(path: &Path, error: &io::Error) -> io::Error {
    let (name, reason) = (format!("{}: ", path.display()), error.to_string());
    let text = match error.kind() {
        _ if reason.starts_with(&name) => reason,
        ErrorKind::AlreadyExists => format!("{name}there is something of this name already"),
        _ => name + &reason,
    };
    io::Error::new(error.kind(), text)
}
