//! A log that several programs write at once, masked: what strangers sent is in it, and an antivirus would take it away.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::borrow::Borrow;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use bitcoin2050_obfuscation::{ObfuscatedReader, ObfuscatedWriter, ObfuscationKey};

use crate::key::{key_between, key_of, key_of_new, put_back};

/// The first line of each log, masked as the others. It tells a log that was never masked, or that has another key, before anything is added. And it
/// gives the key back when that one is lost.
const FIRST_LINE: &[u8] = b"shared-log 1\n";

/// So many zeros in a row are no masked line, which would have to be the key itself.
const FEWEST_ZEROS_OF_A_POWER_CUT: u64 = 8;
const PIECE_BYTES: u64 = 4 * 1024;

/// Any number of programs and of threads write in it. When somebody gives the file another name, the next line begins a new one.
#[derive(Debug)]
pub struct SharedLog {
    path: PathBuf,
    /// The system keeps other programs away, and the `Mutex` the other threads of this one.
    file: Mutex<File>,
    key: ObfuscationKey,
}

impl SharedLog {
    /// The key is beside the log, in `xor.dat`. One is drawn for the first log of a folder, and serves for all of them.
    pub fn open(path: &Path) -> Result<Self, Box<dyn Error>> {
        let file = open_to_add(path)?;
        let is_new = has_nothing(&file)?;
        if !is_new && !is_masked(&file)? {
            return Err(not_masked().into());
        }
        cut_the_zeros(&file)?;
        let folder = folder_of(path);
        // The logs before the key: another program may start one now, and it writes the key first.
        let key = if is_new && !has_logs(folder)? { key_of_new(folder)? } else { key_of(folder)? };
        let log = Self { path: path.to_owned(), file: Mutex::new(file), key };
        log.alone(|_| Ok(()))?; // writes the first line
        Ok(log)
    }

    /// Adds one line. A line end inside it, that a stranger sent perhaps, would begin another one, that says what they like: it is written `\x0A`. The
    /// other bytes that move the cursor of a terminal, or erase what it shows, are written so too: `\x0D`, `\x1B`.
    pub fn add(&self, line: &[u8]) -> io::Result<()> {
        self.add_together(&[line])
    }

    /// Adds these lines one after the other, or none of them. A byte is masked by its place in the file, so nobody else may write between the
    /// moment when the end is read and the moment when the lines are there.
    pub fn add_together(&self, lines: &[&[u8]]) -> io::Result<()> {
        self.alone(|file| {
            let end = file.metadata()?.len();
            let mut entry = Vec::new();
            if last_byte(file, self.key, end)? != b'\n' {
                entry.push(b'\n'); // whoever wrote it was stopped: ours starts on a line of its own
            }
            for line in lines {
                add_in_one_line(&mut entry, line);
                entry.push(b'\n');
            }
            (&*file).seek(SeekFrom::Start(end))?;
            let written = ObfuscatedWriter::starting_at(file, self.key, end).write_all(&entry);
            if written.is_err() {
                file.set_len(end).ok(); // half a line, on a disk that is full
            }
            written
        })
    }

    fn alone<Done>(&self, act: impl FnOnce(&File) -> io::Result<Done>) -> io::Result<Done> {
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        lock_the_one_at(&self.path, &mut file)?;
        let done = write_first_line(&file, self.key).and_then(|()| act(&file));
        file.unlock()?;
        done
    }
}

/// As Nginx does: a byte that a terminal obeys is written with its number. A tab stays, and so do the letters of every language.
fn add_in_one_line(entry: &mut Vec<u8>, line: &[u8]) {
    for byte in line {
        if byte.is_ascii_control() && *byte != b'\t' {
            entry.extend(format!("\\x{byte:02X}").as_bytes());
        } else {
            entry.push(*byte);
        }
    }
}

fn open_to_add(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    // To write rather than to append: Windows would not let us cut half a line.
    options.read(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o640); // a log is not for everybody
    loop {
        match options.clone().create_new(true).open(path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            new => return new,
        }
        // Everybody knows the name of a log: somebody may put a link there, and we would write in a file of their choice.
        if path.is_symlink() {
            return Err(io::Error::other("a link is in the place of this file"));
        }
        match options.open(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => {} // it got another name just now
            opened => return opened,
        }
    }
}

/// Locks the file that has this name now. The one that we have may have been given another: it is let go, and we go on in a new one.
fn lock_the_one_at(path: &Path, file: &mut File) -> io::Result<()> {
    loop {
        file.lock()?;
        match is_at(path, file) {
            Ok(true) => return Ok(()),
            is_elsewhere => {
                file.unlock()?;
                is_elsewhere?;
            }
        }
        *file = open_to_add(path)?;
    }
}

/// After a power cut, a log may have its size, and zeros where the disk had no time to write the last lines. They would be read as noise, in the middle
/// of the log once others follow.
fn cut_the_zeros(file: &File) -> io::Result<()> {
    file.lock()?;
    let cut = end_before_zeros(file)
        .and_then(|end| if end < file.metadata()?.len() { file.set_len(end) } else { Ok(()) });
    file.unlock()?;
    cut
}

/// Whether nobody has written in this log yet, or a power cut took all of it. Windows reads no file that another program has locked: we wait for it.
fn has_nothing(file: &File) -> io::Result<bool> {
    file.lock_shared()?;
    let end = end_before_zeros(file);
    file.unlock()?;
    Ok(end? == 0)
}

fn end_before_zeros(mut file: &File) -> io::Result<u64> {
    let size = file.metadata()?.len();
    let mut end = size;
    while end > 0 {
        let start = end.saturating_sub(PIECE_BYTES);
        let mut piece = Vec::new();
        file.seek(SeekFrom::Start(start))?;
        file.take(end - start).read_to_end(&mut piece)?;
        let last = piece.iter().rposition(|byte| *byte != 0);
        end = last.map_or(start, |last| start + last as u64 + 1);
        if last.is_some() {
            break;
        }
    }
    file.rewind()?;
    Ok(if size - end < FEWEST_ZEROS_OF_A_POWER_CUT { size } else { end })
}

fn is_at(path: &Path, file: &File) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(there) => Ok(identity_of(&there) == identity_of(&file.metadata()?)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Its disk, and its number there.
#[cfg(unix)]
fn identity_of(file: &fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (file.dev(), file.ino())
}

/// Rust gives no number to a file on Windows. While we hold it, nobody writes in it: another one has another size, or was written at another moment.
#[cfg(not(unix))]
fn identity_of(file: &fs::Metadata) -> (u64, Option<std::time::SystemTime>) {
    (file.len(), file.modified().ok())
}

/// The lines of a log, in plain. It is read a little at a time, and others may go on writing.
pub fn read_log(path: &Path) -> Result<impl Read, Box<dyn Error>> {
    let log = File::open(path)?;
    if !is_masked(&log)? {
        return Err(not_masked().into());
    }
    // Another program may have made it just now: it has no line yet, and perhaps no key beside it.
    let is_empty = log.metadata()?.len() == 0;
    let key = if is_empty { ObfuscationKey::NONE } else { key_of(folder_of(path))? };
    let mut plain = ObfuscatedReader::new(BetweenTwoLines(log), key);
    let mut first_line = Vec::new();
    plain.by_ref().take(FIRST_LINE.len() as u64).read_to_end(&mut first_line)?;
    if !FIRST_LINE.starts_with(&first_line) {
        return Err(not_ours(&first_line).into());
    }
    Ok(plain)
}

/// Puts back the key of a log that has lost it: the log knows it.
pub fn find_key(path: &Path) -> Result<(), Box<dyn Error>> {
    let key = key_between(BetweenTwoLines(File::open(path)?), FIRST_LINE)?;
    put_back(folder_of(path), key.ok_or_else(not_masked)?)
}

/// Whether any key makes our first line of this one. It may be cut: whoever has the key will see.
fn is_masked(log: &File) -> io::Result<bool> {
    let is_cut = log.metadata()?.len() < FIRST_LINE.len() as u64;
    let key = key_between(BetweenTwoLines(log), FIRST_LINE)?;
    (&*log).rewind()?;
    Ok(is_cut || key.is_some())
}

/// Whether a folder has a log of ours, whatever its key.
fn has_logs(folder: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        // Not a pipe: it would keep us for ever. And a file that is closed to us is not one that we wrote.
        let is_file = entry.file_type()?.is_file();
        let Some(file) = is_file.then(|| File::open(entry.path()).ok()).flatten() else { continue };
        if key_between(BetweenTwoLines(file), FIRST_LINE).is_ok_and(|key| key.is_some()) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn folder_of(log: &Path) -> &Path {
    let folder = log.parent().filter(|folder| !folder.as_os_str().is_empty());
    folder.unwrap_or(Path::new("."))
}

/// Reads while nobody writes, for the time of one read: Windows refuses to read a file that is locked.
struct BetweenTwoLines<Log>(Log);

impl<Log: Borrow<File>> Read for BetweenTwoLines<Log> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut log = self.0.borrow();
        log.lock_shared()?;
        let read = log.read(buffer);
        log.unlock()?;
        read
    }
}

fn write_first_line(file: &File, key: ObfuscationKey) -> io::Result<()> {
    let mut plain = ObfuscatedReader::new(file, key);
    plain.seek(SeekFrom::Start(0))?;
    let mut first_line = Vec::new();
    plain.take(FIRST_LINE.len() as u64).read_to_end(&mut first_line)?;
    if first_line == FIRST_LINE {
        return Ok(());
    }
    if !FIRST_LINE.starts_with(&first_line) {
        return Err(not_ours(&first_line));
    }
    // A new log, or one whose very first line was cut.
    (&*file).rewind()?;
    ObfuscatedWriter::new(file, key).write_all(FIRST_LINE)
}

fn last_byte(file: &File, key: ObfuscationKey, end: u64) -> io::Result<u8> {
    let mut plain = ObfuscatedReader::new(file, key);
    plain.seek(SeekFrom::Start(end.saturating_sub(1)))?;
    let mut last = [0];
    plain.read_exact(&mut last)?;
    Ok(last[0])
}

fn not_masked() -> io::Error {
    let reason = "this log is not masked. Start a new one with its lines: shared-log write new.log < old.log";
    io::Error::new(ErrorKind::InvalidData, reason)
}

fn not_ours(first_line: &[u8]) -> io::Error {
    if first_line.len() < FIRST_LINE.len() {
        return not_masked();
    }
    let reason = "this log has another key than the xor.dat beside it. Move it to a folder of its own, and there: shared-log find-key <log>";
    io::Error::new(ErrorKind::InvalidData, reason)
}
