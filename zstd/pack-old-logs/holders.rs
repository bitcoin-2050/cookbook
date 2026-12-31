//! Whether a program has a file open. The system knows it, and the usual servers keep their log open for months.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::io;
use std::path::Path;
#[cfg(unix)]
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holders {
    Nobody,
    Somebody,
    /// None that we see. The programs of other accounts are shown to the administrator alone.
    #[cfg_attr(windows, allow(dead_code, reason = "Windows hides none"))]
    PerhapsHidden,
}

/// Close the file before you ask: this program counts too.
#[cfg(unix)]
pub fn holders_of(file: &Path) -> io::Result<Holders> {
    let processes = Path::new("/proc");
    if processes.join("self/fd").exists() {
        return holders_among(processes, file);
    }
    // Without `/proc`, on macOS for example, `lsof` knows.
    let seen = Command::new("lsof").args(["-w", "-t", "--"]).arg(file).output()?;
    if !seen.stdout.is_empty() {
        return Ok(Holders::Somebody);
    }
    // It answers 1 and says nothing when nobody has the file, and complains when it could not look.
    let has_looked = seen.status.code() == Some(1) && seen.stderr.is_empty();
    let user = Command::new("id").arg("-u").output()?;
    let sees_all = has_looked && user.stdout.trim_ascii() == b"0";
    Ok(if sees_all { Holders::Nobody } else { Holders::PerhapsHidden })
}

/// `/proc/<process>/fd` has a link to each file that this process has open, whatever its name has become.
#[cfg(unix)]
pub fn holders_among(processes: &Path, file: &Path) -> io::Result<Holders> {
    use std::os::unix::fs::MetadataExt;
    let place_of = |path: &Path| fs::metadata(path).map(|file| (file.dev(), file.ino()));
    let is_hidden = |error: &io::Error| error.kind() == io::ErrorKind::PermissionDenied;
    let wanted = place_of(file)?;
    let mut holders = Holders::Nobody;
    for process in fs::read_dir(processes)? {
        let process = process?.path();
        // Any other error: this is no process, or it has ended.
        match fs::read_dir(process.join("fd")) {
            Ok(open_files) => {
                for open_file in open_files.flatten() {
                    match place_of(&open_file.path()) {
                        Ok(place) if place == wanted => return Ok(Holders::Somebody),
                        Err(error) if is_hidden(&error) => holders = Holders::PerhapsHidden,
                        _ => {}
                    }
                }
            }
            Err(error) if is_hidden(&error) => holders = Holders::PerhapsHidden,
            Err(_) => {}
        }
    }
    Ok(holders)
}

/// Whether the system refuses a file because a program has it for itself alone. Only Windows gives it so.
pub fn is_held_alone(error: &io::Error) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    cfg!(windows) && error.raw_os_error() == Some(ERROR_SHARING_VIOLATION)
}

/// Windows gives a file to one program alone if it asks so, and refuses when another one has it.
#[cfg(windows)]
pub fn holders_of(file: &Path) -> io::Result<Holders> {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARED_WITH_NOBODY: u32 = 0;
    match fs::OpenOptions::new().read(true).share_mode(SHARED_WITH_NOBODY).open(file) {
        Ok(_) => Ok(Holders::Nobody),
        Err(error) if is_held_alone(&error) => Ok(Holders::Somebody),
        Err(error) => Err(error),
    }
}
