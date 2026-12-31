//! Another program reads your file for an instant: an antivirus after each change, a backup at
//! night. Windows then lets nobody replace it or remove it. `rename` and `remove` try again until it
//! is over. `folder_apart` makes a folder that the other accounts of the computer cannot write in.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::File;
use std::hash::RandomState;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

/// A file held for longer is not held for an instant: the error comes.
const LONGEST_HOLD: Duration = Duration::from_secs(10);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(20);

/// `fs::rename`. What has the name `to` already is replaced.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    once_released(to.as_ref(), || fs::rename(from.as_ref(), to.as_ref()))
}

/// `fs::remove_file`.
pub fn remove(path: impl AsRef<Path>) -> io::Result<()> {
    once_released(path.as_ref(), || fs::remove_file(path.as_ref()))
}

fn once_released(path: &Path, change: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let start = Instant::now();
    loop {
        match change() {
            Err(error) if start.elapsed() < LONGEST_HOLD && is_held(path, &error) => {
                thread::sleep(TIME_BETWEEN_TRIES);
            }
            done => return done,
        }
    }
}

/// Of a file to replace, Windows only says "access denied", as when you have no right to it: opening
/// it for its removal tells which.
#[cfg(windows)]
fn is_held(path: &Path, error: &io::Error) -> bool {
    use std::os::windows::fs::OpenOptionsExt;

    const HELD_BY_ANOTHER: Option<i32> = Some(32); // ERROR_SHARING_VIOLATION
    const TO_REMOVE_IT: u32 = 0x1_0000; // DELETE
    if error.kind() != io::ErrorKind::PermissionDenied {
        return error.raw_os_error() == HELD_BY_ANOTHER;
    }
    let opened = fs::OpenOptions::new().access_mode(TO_REMOVE_IT).open(path);
    opened.is_err_and(|error| error.raw_os_error() == HELD_BY_ANOTHER)
}

/// The other systems let a file be read and replaced at once.
#[cfg(not(windows))]
fn is_held(_path: &Path, _error: &io::Error) -> bool {
    false
}

/// Somebody may have made a folder under our name, and under the next ones.
const MOST_NAMES: u32 = 1_000;
/// In the folder, so that one that somebody else made under this name later is not taken for it.
const MARK: &str = "made-by";

/// A folder in `all`, out of that of the account: what is in it does not go back in time when a
/// backup puts the whole account back. On Windows everybody may make one there, under your name too,
/// and remains its master. So only one that we made is good: `own`, that is closed to the others,
/// remembers its name and its mark.
pub fn folder_apart(all: &Path, own: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(all)?;
    fs::create_dir_all(own)?;
    let note = own.join(format!("{name}.apart"));
    // Two programs that start together would make two of them. The lock goes with its file.
    let lock = File::create(note.with_extension("lock"))?;
    lock.lock()?;
    match fs::read_to_string(&note) {
        Ok(noted) => {
            if let Some(folder) = the_one_we_made(all, &noted) {
                return Ok(folder);
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let (its_name, folder) = new_folder_for_us(all, name)?;
    let mark = random_mark();
    write_whole(&folder.join(MARK), &mark)?;
    let next = note.with_extension("next");
    write_whole(&next, &format!("{mark}\n{its_name}"))?;
    rename(&next, &note)?;
    Ok(folder)
}

fn the_one_we_made(all: &Path, noted: &str) -> Option<PathBuf> {
    let (mark, its_name) = noted.split_once('\n')?;
    let folder = all.join(its_name);
    let is_ours = fs::read_to_string(folder.join(MARK)).is_ok_and(|found| found == mark);
    is_ours.then_some(folder)
}

fn new_folder_for_us(all: &Path, name: &str) -> io::Result<(String, PathBuf)> {
    for number in 1..=MOST_NAMES {
        let its_name = if number == 1 { name.to_owned() } else { format!("{name}-{number}") };
        let folder = all.join(&its_name);
        match fs::create_dir(&folder) {
            Ok(()) => close_to_the_others(&folder)?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
        // Somebody who was quick enough put something in it before it was closed.
        if fs::read_dir(&folder)?.next().is_none() {
            return Ok((its_name, folder));
        }
    }
    Err(io::Error::other("somebody has made a folder under each of our names"))
}

/// Nobody guesses it: the keys of a `RandomState` come from the system.
fn random_mark() -> String {
    use std::hash::BuildHasher as _;
    let half = || RandomState::new().hash_one(MARK);
    format!("{:016x}{:016x}", half(), half())
}

fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// A new folder has the rights of the one above it. `icacls`, a program of Windows, takes these
/// away, and leaves it to this account, to the system and to the administrators.
#[cfg(windows)]
fn close_to_the_others(folder: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};

    /// By their numbers: their names change with the language of the system.
    const SYSTEM_AND_ADMINISTRATORS: [&str; 2] = ["S-1-5-18", "S-1-5-32-544"];
    let programs = programs_of_windows(std::env::var_os("SystemRoot"))?;

    let asked = Command::new(programs.join("whoami.exe"))
        .args(["/user", "/fo", "csv", "/nh"])
        .stdin(Stdio::null())
        .output()?;
    let said = String::from_utf8_lossy(&asked.stdout);
    let us = said.trim_end().rsplit(',').next().map(|number| number.trim_matches('"'));
    let us = us.filter(|number| number.starts_with("S-1-"));
    let us = us.ok_or_else(|| io::Error::other("Windows does not say which account this is"))?;

    let [system, administrators] = SYSTEM_AND_ADMINISTRATORS;
    let rights = [us, system, administrators].map(|who| format!("*{who}:(OI)(CI)F"));
    let status = Command::new(programs.join("icacls.exe"))
        .arg(folder)
        .args(["/inheritance:r", "/grant:r"])
        .args(rights)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() { Ok(()) } else { Err(io::ErrorKind::PermissionDenied.into()) }
}

/// Its programs are called by their whole path: the shell of Git has a `whoami` of its own, and the
/// folder where we are may have one too. A folder of Windows that is on no disk starts nothing.
#[cfg(windows)]
pub fn programs_of_windows(system_root: Option<std::ffi::OsString>) -> io::Result<PathBuf> {
    use std::path::{Component, Prefix};

    let folder = PathBuf::from(system_root.unwrap_or_default());
    let is_on_a_disk = folder.has_root()
        && matches!(folder.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)));
    if is_on_a_disk {
        Ok(folder.join("System32"))
    } else {
        Err(io::Error::other("SystemRoot does not name the folder of Windows"))
    }
}

#[cfg(unix)]
fn close_to_the_others(folder: &Path) -> io::Result<()> {
    fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700))
}
