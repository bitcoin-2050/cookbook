//! What must survive a cut of power: every job that was sent, and every one that is done.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use bitcoin2050_primitives::{Sha256, hex};

/// A file that starts otherwise is no journal, and stays as it is.
const FIRST_LINE: &str =
    "# the jobs that were sent, and what became of them: each line ends with its sum\n";
/// That of a journal whose lines had no sum yet. Those that are added to it have one.
const FIRST_LINE_WITHOUT_SUMS: &str = "# the jobs that were sent, and what became of them\n";
/// Before the sum at the end of a line: `office / add export 1 60 #3f9a21b0`.
const SUM_MARK: &str = " #";
/// Of its SHA-256: one line in four billion is changed by the disk, and passes.
const SUM_BYTES: usize = 4;

pub struct Journal {
    file: File,
    _held: Held,
}

/// A lock, let go as soon as it is dropped, when the file is refused too. Closing is not enough: a program that another thread is starting has a copy of
/// the file for an instant, and whoever came next would find it locked.
struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.unlock().ok();
    }
}

impl Journal {
    /// Opens the journal, or starts it, and gives its lines but the first. A last line cut by a crash is taken out: nobody was told that it was noted.
    pub fn open(path: &Path) -> Result<(Self, Vec<String>), String> {
        let named = |error: io::Error| format!("{}: {error}", path.display());
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        // The lock is a file beside, empty: Windows lets nobody read a file that is locked.
        let mut lock = path.as_os_str().to_owned();
        lock.push(".lock");
        let held = Held(open_ours(Path::new(&lock), &options).map_err(named)?);
        match held.0.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(format!("{}: another queue is using it", path.display()));
            }
            Err(TryLockError::Error(error)) => return Err(named(error)),
        }
        let mut file = open_ours(path, &options).map_err(named)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(named)?;
        if is_a_beginning(&bytes) {
            bytes = FIRST_LINE.into();
            file.rewind().map_err(named)?;
            file.write_all(&bytes).map_err(named)?;
            sync_folder_of(path).map_err(named)?;
        }
        let has_sums = bytes.starts_with(FIRST_LINE.as_bytes());
        if !has_sums && !bytes.starts_with(FIRST_LINE_WITHOUT_SUMS.as_bytes()) {
            let path = path.display();
            return Err(format!("{path}: this is not a journal of jobs, and stays as it is"));
        }
        if last_end_is_changed(&bytes) {
            let number = bytes.split_inclusive(|byte| *byte == b'\n').count();
            return Err(changed_by_the_disk(number));
        }
        bytes.truncate(end_of_the_whole_lines(&bytes));
        file.set_len(bytes.len() as u64).map_err(named)?;
        file.seek(SeekFrom::End(0)).map_err(named)?;
        let text = String::from_utf8(bytes);
        let text = text.map_err(|error| format!("{}: {error}", path.display()))?;
        Ok((Self { file, _held: held }, lines_of(&text, has_sums)?))
    }

    /// Comes back once the line is on the disk.
    pub fn write(&mut self, line: &str) -> io::Result<()> {
        self.file.write_all(format!("{line}{SUM_MARK}{}\n", sum_of(line)).as_bytes())?;
        self.file.sync_data()
    }
}

/// Without their sums, and without the first one. When not all have a sum, those of before come first.
fn lines_of(text: &str, all_have_sums: bool) -> Result<Vec<String>, String> {
    let (mut lines, mut must_have_one) = (Vec::new(), all_have_sums);
    for (number, line) in (1..).zip(text.lines()).skip(1) {
        match without_its_sum(line) {
            Some(written) => {
                lines.push(written.to_owned());
                must_have_one = true;
            }
            None if must_have_one => return Err(changed_by_the_disk(number)),
            None => lines.push(line.to_owned()),
        }
    }
    Ok(lines)
}

fn sum_of(line: &str) -> String {
    hex::encode(&Sha256::digest(line.as_bytes())[..SUM_BYTES])
}

/// What was written, when its sum says that it is still so.
fn without_its_sum(line: &str) -> Option<&str> {
    let (written, sum) = line.rsplit_once(SUM_MARK)?;
    (sum == sum_of(written)).then_some(written)
}

/// The end of the last line is another byte than ours, and the line is whole: no crash does that, and somebody was told that it was noted.
fn last_end_is_changed(bytes: &[u8]) -> bool {
    let last = bytes.split_inclusive(|byte| *byte == b'\n').next_back().unwrap_or_default();
    let Some((end, line)) = last.split_last() else {
        return false;
    };
    let is_whole = str::from_utf8(line).is_ok_and(|line| without_its_sum(line).is_some());
    is_whole && !matches!(*end, b'\n' | 0)
}

fn changed_by_the_disk(number: usize) -> String {
    format!(
        "line {number} of the journal: the disk has changed it. Put your copy of the journal back, or take out the lines of this job"
    )
}

/// A new file, or one that was cut in its first line: the disk may have left zeros there.
fn is_a_beginning(bytes: &[u8]) -> bool {
    let first_line = FIRST_LINE.as_bytes();
    let is_ours = |(byte, ours): (&u8, &u8)| byte == ours || *byte == 0;
    let is_cut = bytes.len() < first_line.len() || bytes.contains(&0);
    is_cut && bytes.len() <= first_line.len() && bytes.iter().zip(first_line).all(is_ours)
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

/// The name of a new file is on the disk once its folder is. Windows does it by itself.
fn sync_folder_of(path: &Path) -> io::Result<()> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    if cfg!(unix) { File::open(folder.unwrap_or(Path::new(".")))?.sync_all() } else { Ok(()) }
}

/// A crash may leave a last line without its end, or with zeros where the disk had no time to write: up to its end, or from its start. A zero in the
/// middle of a line is something else, that its sum tells.
fn end_of_the_whole_lines(bytes: &[u8]) -> usize {
    let last = bytes.split_inclusive(|byte| *byte == b'\n').next_back().unwrap_or_default();
    let is_whole = last.ends_with(b"\n") && !last.starts_with(&[0]);
    if is_whole { bytes.len() } else { bytes.len() - last.len() }
}
