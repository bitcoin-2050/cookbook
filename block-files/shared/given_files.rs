//! The files that somebody gives, by their names or with a whole folder. The copy of a disk holds more than files: a pipe waits for ever for
//! somebody to write in it, and a link may lead back to where we are.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File, FileType, Metadata};
use std::io;
use std::iter;
use std::path::{Path, PathBuf};

/// Opens a file, and nothing that would keep us waiting: a pipe, a socket or a device is an error.
pub fn open_file(path: &Path) -> io::Result<File> {
    refuse_others(&fs::metadata(path)?)?; // before: to open a pipe is to wait already
    let file = File::open(path)?;
    refuse_others(&file.metadata()?)?; // after: something else may have taken this name
    Ok(file)
}

fn refuse_others(kind: &Metadata) -> io::Result<()> {
    if kind.is_file() {
        return Ok(());
    }
    let found = if kind.is_dir() { "a folder" } else { "a pipe, a socket or a device" };
    Err(io::Error::other(format!("this is no file: {found}")))
}

/// `given`, or every file of this folder and of those inside, by order of their names. What is not a file comes too, for `open_file` to refuse
/// it by its name. A link inside is an error: what it leads to is not in the folder, or is there already.
pub fn files_in(given: &Path) -> impl Iterator<Item = Result<PathBuf, String>> + use<> {
    // Whoever gives a link wants what it leads to.
    let mut waiting =
        vec![(given.to_owned(), fs::metadata(given).ok().map(|there| there.file_type()))];
    iter::from_fn(move || {
        while let Some((path, kind)) = waiting.pop() {
            match kind {
                Some(kind) if kind.is_dir() => match inside(&path) {
                    Ok(entries) => waiting.extend(entries),
                    Err(error) => return Some(Err(format!("{}: {error}", path.display()))),
                },
                Some(kind) if kind.is_symlink() => {
                    let words = "a link is not followed: give what it leads to";
                    return Some(Err(format!("{}: {words}", path.display())));
                }
                _ => return Some(Ok(path)),
            }
        }
        None
    })
}

/// The last name first: they are taken from the end.
fn inside(folder: &Path) -> io::Result<Vec<(PathBuf, Option<FileType>)>> {
    let entries = fs::read_dir(folder)?.map(|entry| {
        let entry = entry?;
        Ok((entry.path(), entry.file_type().ok()))
    });
    let mut entries = entries.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by(|(one, _), (other, _)| other.cmp(one));
    Ok(entries)
}
