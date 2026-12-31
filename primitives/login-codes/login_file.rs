//! A login in a file of its own. In your product, this is a line of the table of the accounts.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::codes::Login;
use crate::held_file;
use crate::new_file::{NewFile, refuse_if_others_read};

/// Never over the login of somebody else, and whole or not at all.
pub fn create(path: &Path, login: &Login) -> io::Result<()> {
    let written = NewFile::create_private(path).and_then(|mut file| {
        writeln!(file, "{}", login.to_text())?;
        file.keep()
    });
    written.map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => {
            let words = "there is a file of this name already: take another name";
            io::Error::new(error.kind(), format!("{}: {words}", path.display()))
        }
        _ => error,
    })
}

/// Reads the login, lets `work` change it, and writes it again. One at a time: a code sent twice at the same moment opens once.
pub fn update<Answer>(path: &Path, work: impl FnOnce(&mut Login) -> Answer) -> io::Result<Answer> {
    let mut login = read(path)?;
    // The lock has a file of its own, since that of the login is replaced. It goes with `_lock`, whatever happens.
    let _lock = lock(&with_ending(path, ".lock"))?;
    login.clone_from(&read(path)?);
    let answer = work(&mut login);

    // A new file that takes the name of the old one: a power cut leaves one or the other, whole.
    let unfinished = with_ending(path, ".unfinished");
    // What a power cut left, or a link that somebody put there: it goes away, and is never followed.
    fs::remove_file(&unfinished).ok();
    let file = for_its_owner().create_new(true).open(&unfinished);
    let written = file.and_then(|file| write(file, &login));
    written
        .and_then(|()| held_file::rename(&unfinished, path))
        .and_then(|()| sync_folder_of(path))
        .map_err(|error| named(path, &error))?;
    Ok(answer)
}

pub fn read(path: &Path) -> io::Result<Login> {
    let text = fs::read_to_string(path).map_err(|error| named(path, &error))?;
    let not_a_login = || io::Error::other(format!("{}: this is not a login", path.display()));
    let login = Login::from_text(&text).ok_or_else(not_a_login)?;
    refuse_if_others_read(path, "login")?;
    Ok(login)
}

fn lock(path: &Path) -> io::Result<File> {
    let file = open_ours(path, &for_its_owner());
    file.and_then(|file| file.lock().map(|()| file)).map_err(|error| named(path, &error))
}

/// Opens a file of ours, or makes it. Everybody knows its name: somebody may put a link there, and we would write in a file of their choice.
fn open_ours(path: &Path, options: &OpenOptions) -> io::Result<File> {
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

fn write(mut file: File, login: &Login) -> io::Result<()> {
    writeln!(file, "{}", login.to_text())?;
    file.sync_all()
}

/// A name that comes is on the disk once its folder is: without it, a power cut would make a used code good again. Windows does it by
/// itself.
fn sync_folder_of(path: &Path) -> io::Result<()> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    if cfg!(unix) { File::open(folder.unwrap_or(Path::new(".")))?.sync_all() } else { Ok(()) }
}

/// Nobody else on this machine may read it.
fn for_its_owner() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

/// `alice.login.lock`: added at the end, so that `john.smith` and `john.doe` have each their own.
fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    PathBuf::from(name)
}

fn named(path: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}
