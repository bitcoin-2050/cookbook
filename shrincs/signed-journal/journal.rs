//! A journal whose every line holds the digest of all those before it, with a signature now and then that covers the whole.
//!
//! After a first line that says what the file is, a line reads `<digest> event <text>` or `<digest> signature <hexadecimal>`. Its digest is
//! the SHA-256 of the digest before it, then of the rest of the line. The first digest is that of the first line.

#![allow(dead_code, reason = "a program that only checks does not write")]

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

use crate::files::{named, open_lock, open_ours, with_ending};

/// Ties a signature to the journals of this program. Write your own.
const CONTEXT: &[u8] = b"journal of my-shop v1";
pub const FIRST_LINE: &str = "signed journal v1\n";
const EVENT: &str = "event";
const SIGNATURE: &str = "signature";
pub const DIGEST_CHARACTERS: usize = 64;
/// With its digest and its end. A signature takes 11,630. The journal may come from somebody whom nobody trusts: a line without an end would fill the memory
/// of the one who checks it.
const MOST_LINE_BYTES: usize = 65_536;
/// Those of Unicode too: a program that shows the journal would make two lines of one, and the second one could look like another event.
const LINE_ENDS: [char; 7] = ['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'];
const TAKEN_AWAY: &str =
    "it was removed or moved while it was open, and this line is nowhere: open the journal again";
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(20);

/// A journal to write in. Your server opens it once, and adds as many lines as it likes.
#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    /// The same from the root: a server may work in another folder later on.
    whole_path: PathBuf,
    file: File,
    held: File,
    head: Head,
}

impl Drop for Journal {
    fn drop(&mut self) {
        // Closing is not enough: a program that another thread is starting has a copy of the file for an instant.
        self.held.unlock().ok();
    }
}

/// Where a journal is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub lines: u64,
    /// The digest of the last line: it stands for all of them.
    pub digest: [u8; 32],
    /// The lines that the last signature covers.
    pub signed_lines: u64,
    signatures: u64,
    whole_bytes: u64,
    /// Whether half a line follows: the program stopped while it wrote.
    pub is_cut: bool,
}

impl Journal {
    /// Opens the journal, or begins one. It waits for another program that writes in it, `patience` at most: two at once would give one
    /// digest to two lines.
    pub fn open(path: &Path, patience: Duration) -> Result<Self, String> {
        // The lock is a file beside, empty: Windows lets nobody read a file that is locked.
        let lock_file = with_ending(path, ".lock");
        let held = open_lock(&lock_file).map_err(|error| named(&lock_file, &error))?;
        take_lock(&held, patience).map_err(|why| named(path, &why))?;
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        let mut file = open_ours(path, &options).map_err(|error| named(path, &error))?;
        begin_if_new(&mut file).map_err(|error| named(path, &error))?;

        let head =
            read_lines(BufReader::new(&file), None, None).map_err(|why| named(path, &why))?;
        // Half a line after a crash goes away: nobody was told that it was written.
        let ready = file.set_len(head.whole_bytes);
        let ready = ready.and_then(|()| file.seek(SeekFrom::Start(head.whole_bytes)));
        ready.map_err(|error| named(path, &error))?;
        let whole_path = std::path::absolute(path).map_err(|error| named(path, &error))?;
        Ok(Self { path: path.to_owned(), whole_path, file, held, head })
    }

    /// The digest of the last line. In the first event of another journal, it says which one came before.
    pub fn digest(&self) -> [u8; 32] {
        self.head.digest
    }

    /// Adds a line, and gives its number. It is on the disk before you are told. An error when the journal is not there any more: open it again, which begins
    /// a new one.
    pub fn add(&mut self, text: &str) -> Result<u64, String> {
        if text.contains(LINE_ENDS) {
            return Err("an event is one line".to_owned());
        }
        if DIGEST_CHARACTERS + format!(" {EVENT} {text}\n").len() > MOST_LINE_BYTES {
            let advice = "put it in a file, and the SHA-256 of this file here";
            return Err(format!("an event is too long: {advice}"));
        }
        self.write_line(EVENT, text).map_err(|error| named(&self.path, &error))
    }

    /// Covers every line so far, and gives what to keep in another place: how many lines, and their digest. The next signature asks for it.
    ///
    /// A thief can write the whole journal again, and leave the signatures out: nothing in the file shows it. A signature of today would make
    /// it good. So the one who signs says what they know: that it is the first time, or the digest of the last one.
    pub fn sign(&mut self, secret_key: &SecretKey, before: Before) -> Result<Head, String> {
        self.file.rewind().map_err(|error| named(&self.path, &error))?;
        let public_key = secret_key.public_key().to_bytes();
        let kept = if let Before::Signed(digest) = &before { Some(digest) } else { None };
        let covered = read_lines(BufReader::new(&self.file), Some(&public_key), kept)
            .map_err(|why| named(&self.path, &why))?;
        if before == Before::First && covered.signatures > 0 {
            let why = "it is signed already: give the digest that the last signature gave";
            return Err(named(&self.path, &why));
        }
        let signature = sign_stateless(&covered.digest, CONTEXT, secret_key, None);
        let signature = signature.map_err(|error| error.to_string())?;
        self.write_line(SIGNATURE, &hex::encode(signature.as_bytes()))
            .map_err(|error| named(&self.path, &error))?;
        Ok(covered)
    }

    fn write_line(&mut self, kind: &str, text: &str) -> io::Result<u64> {
        if !leads_to(&self.whole_path, &self.file)? {
            return Err(io::Error::other(TAKEN_AWAY));
        }
        let rest = format!(" {kind} {text}");
        let digest = next_digest(&self.head.digest, rest.as_bytes());
        let line = format!("{}{rest}\n", hex::encode(&digest));
        // After the last whole line. The disk may have been full in the middle of the one before: behind half a line, nothing would be read again.
        self.file.set_len(self.head.whole_bytes)?;
        self.file.seek(SeekFrom::Start(self.head.whole_bytes))?;
        let written = self.file.write_all(line.as_bytes()).and_then(|()| self.file.sync_data());
        written.inspect_err(|_| {
            // Whoever checks the journal before the next line finds no half of this one.
            self.file.set_len(self.head.whole_bytes).ok();
        })?;
        self.head.lines += 1;
        self.head.digest = digest;
        self.head.whole_bytes += line.len() as u64;
        Ok(self.head.lines)
    }
}

/// What the one who signs knows of the journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Before {
    /// Nobody signed it yet.
    First,
    /// The digest that the last signature gave.
    Signed([u8; 32]),
}

/// What makes you believe that the lines are those that were written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    /// A signature covers one line at least.
    Signature,
    /// The journal holds this digest, that `sign` gave one day. One that no longer does was cut, or begun again.
    Digest([u8; 32]),
    /// For a journal that is not signed yet, on its first day. Whoever writes in the file may have written all of it.
    Nothing,
}

/// Reads the whole journal, and checks that no line was changed and that every signature is good.
pub fn check(path: &Path, public_key: &[u8], proof: Proof) -> Result<Head, String> {
    let file = File::open(path).map_err(|error| named(path, &error))?;
    let kept = if let Proof::Digest(digest) = &proof { Some(digest) } else { None };
    let head = read_lines(BufReader::new(file), Some(public_key), kept)
        .map_err(|why| named(path, &why))?;
    if head.is_cut {
        return Err(named(path, &format!("line {}: it was cut", head.lines + 1)));
    }
    if proof == Proof::Signature && head.signed_lines == 0 {
        let why = "no line is signed: whoever writes in this file may have written them all";
        return Err(named(path, &why));
    }
    Ok(head)
}

fn read_lines(
    mut lines: impl BufRead,
    public_key: Option<&[u8]>,
    mut kept: Option<&[u8; 32]>,
) -> Result<Head, String> {
    let mut line = Vec::new();
    // No more than its length: another file, without a line end, would be read whole.
    let first = lines.by_ref().take(FIRST_LINE.len() as u64).read_to_end(&mut line);
    first.map_err(|error| error.to_string())?;
    if line != FIRST_LINE.as_bytes() {
        return Err("this is not a journal".to_owned());
    }
    let mut head = Head {
        lines: 0,
        digest: Sha256::digest(FIRST_LINE.as_bytes()),
        signed_lines: 0,
        signatures: 0,
        whole_bytes: FIRST_LINE.len() as u64,
        is_cut: false,
    };
    kept = kept.filter(|kept| **kept != head.digest); // that of a journal without a line yet
    loop {
        line.clear();
        let place = head.lines + 1;
        let refused = |why: &str| format!("line {place}: {why}");
        // One more byte than a line has, to tell a longer one.
        let mut start = lines.by_ref().take(MOST_LINE_BYTES as u64 + 1);
        let read = start.read_until(b'\n', &mut line);
        read.map_err(|error| refused(&error.to_string()))?;
        if line.is_empty() {
            return match kept {
                Some(_) => Err("the line of the digest that you kept is gone".to_owned()),
                None => Ok(head),
            };
        }
        if line.len() > MOST_LINE_BYTES {
            let why = "bytes, and `add` writes none so long";
            return Err(refused(&format!("it has more than {MOST_LINE_BYTES} {why}")));
        }
        let line_bytes = line.len() as u64;
        let Some(line) = line.strip_suffix(b"\n") else {
            head.is_cut = true;
            return Ok(head);
        };
        let (digest, rest) =
            line.split_at_checked(DIGEST_CHARACTERS).ok_or_else(|| refused("it is too short"))?;
        let expected = next_digest(&head.digest, rest);
        if digest != hex::encode(&expected).as_bytes() {
            return Err(refused("it was changed, or a line was added or removed before it"));
        }
        if let Some(digits) = rest.strip_prefix(format!(" {SIGNATURE} ").as_bytes()) {
            if let Some(public_key) = public_key {
                let signature = str::from_utf8(digits).ok().and_then(|text| hex::decode(text).ok());
                verify(&head.digest, &signature.unwrap_or_default(), CONTEXT, public_key)
                    .map_err(|_| refused("the journal was not signed by this key"))?;
            }
            head.signed_lines = head.lines;
            head.signatures += 1;
        }
        head.digest = expected;
        kept = kept.filter(|kept| **kept != expected);
        head.lines = place;
        head.whole_bytes += line_bytes;
    }
}

/// A system lets go of a file that somebody removes, or gives another name: whoever holds it writes on, and nobody reads it any more.
fn leads_to(path: &Path, file: &File) -> io::Result<bool> {
    match place_at(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        there => Ok(there? == place_of(file)?),
    }
}

/// The disk of a file, and its number there.
type Place = (u64, u64);

#[cfg(unix)]
fn place_at(path: &Path) -> io::Result<Place> {
    std::fs::metadata(path).map(|metadata| place_in(&metadata))
}

#[cfg(unix)]
fn place_of(file: &File) -> io::Result<Place> {
    file.metadata().map(|metadata| place_in(&metadata))
}

#[cfg(unix)]
fn place_in(metadata: &std::fs::Metadata) -> Place {
    use std::os::unix::fs::MetadataExt;
    (metadata.dev(), metadata.ino())
}

#[cfg(windows)]
fn place_at(path: &Path) -> io::Result<Place> {
    place_of(&File::open(path)?)
}

/// Not the moment when it was made: on a disk that has short names, a file takes that of the one that had its name some seconds before.
#[cfg(windows)]
fn place_of(file: &File) -> io::Result<Place> {
    let seen = winapi_util::file::information(file)?;
    Ok((seen.volume_serial_number(), seen.file_index()))
}

pub fn next_digest(previous: &[u8; 32], rest_of_line: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(previous);
    hasher.update(rest_of_line);
    hasher.finalize()
}

/// Writes the first line of a new journal, or of one whose first line was cut by a crash.
fn begin_if_new(file: &mut File) -> io::Result<()> {
    let mut start = Vec::new();
    file.take(FIRST_LINE.len() as u64).read_to_end(&mut start)?;
    file.rewind()?;
    if start.len() < FIRST_LINE.len() && FIRST_LINE.as_bytes().starts_with(&start) {
        file.write_all(FIRST_LINE.as_bytes())?;
        file.sync_all()?;
        file.rewind()?;
    }
    Ok(())
}

fn take_lock(file: &File, patience: Duration) -> Result<(), String> {
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::Error(error)) => return Err(error.to_string()),
            Err(TryLockError::WouldBlock) if start.elapsed() >= patience => {
                return Err("another program writes in this journal".to_owned());
            }
            Err(TryLockError::WouldBlock) => thread::sleep(TIME_BETWEEN_TRIES),
        }
    }
}
