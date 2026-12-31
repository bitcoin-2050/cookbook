//! The key of a folder of masked files, `xor.dat`: drawn once, before the first file, and never a second time. A new key would make noise of the files
//! that are there, and nobody would know until the day when one is needed.
//!
//! A key that is lost is often found again: it has eight bytes, and so does the start of many files, which everybody knows.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::array;
use std::error::Error;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use bitcoin2050_obfuscation::{
    KeyFileError, ObfuscationKey, read_key_file, read_or_create_key_file,
};

pub const KEY_FILE: &str = "xor.dat";
/// The same eight bytes: a disk that changes one bit of the key makes noise of every file, and nothing else would say so. Its name begins as that of the key,
/// so that no program here takes it for a file of yours.
pub const COPY_FILE: &str = "xor.dat.copy";
const KEY_BYTES: usize = 8;
/// Enough to be sure that two files are the same, once their first eight bytes have given the key.
const COMPARED_BYTES: u64 = 64 * 1024;

/// How files that people send often begin.
pub const KNOWN_STARTS: [[u8; KEY_BYTES]; 24] = [
    *b"\x89PNG\r\n\x1a\n",
    *b"\xff\xd8\xff\xe0\x00\x10JF", // JPEG
    *b"%PDF-1.3",
    *b"%PDF-1.4",
    *b"%PDF-1.5",
    *b"%PDF-1.6",
    *b"%PDF-1.7",
    *b"%PDF-2.0",
    *b"PK\x03\x04\x14\x00\x06\x00", // the documents of an office, then other archives
    *b"PK\x03\x04\x14\x00\x00\x00",
    *b"PK\x03\x04\x14\x00\x00\x08",
    *b"PK\x03\x04\x14\x00\x08\x00",
    *b"PK\x03\x04\x14\x00\x08\x08",
    *b"PK\x03\x04\x0a\x00\x00\x00",
    *b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1", // the documents of an older office
    *b"\x00\x00\x00\x14ftyp",             // MP4, MOV and the photos of some telephones
    *b"\x00\x00\x00\x18ftyp",
    *b"\x00\x00\x00\x1cftyp",
    *b"\x00\x00\x00\x20ftyp",
    *b"\x00\x00\x00\x24ftyp",
    *b"\x00\x00\x00\x28ftyp",
    *b"\x00\x00\x00\x01Bud1", // `.DS_Store`, that a Mac leaves in the folders that it shows
    *b"<!DOCTYP",
    *b"<?xml ve",
];

/// For a folder that has no masked file yet. Several programs that start together all get the same key. One that lost its key and has the copy may be
/// that of files which went elsewhere: no other key is drawn, and the copy stays.
pub fn key_of_new(folder: &Path) -> Result<ObfuscationKey, Box<dyn Error>> {
    if copy_in(folder) != KeyCopy::Absent {
        return key_of(folder);
    }
    let key = read_or_create_key_file(&folder.join(KEY_FILE))?;
    refuse_zeros(folder, key)?;
    write_copy(folder, key)?;
    Ok(key)
}

/// For a folder that has masked files. A folder of before has no copy of its key: nothing says there that the disk has changed it.
pub fn key_of(folder: &Path) -> Result<ObfuscationKey, Box<dyn Error>> {
    let path = folder.join(KEY_FILE);
    let key = read_key_file(&path).map_err(|error| match error {
        // Empty most of the time, after a power cut or on a full disk.
        KeyFileError::WrongLength { .. } => format!("{error}: {}", how_to_mend(folder)),
        error => error.to_string(),
    })?;
    let key = key.ok_or_else(|| format!("{} is gone: {}", path.display(), how_to_mend(folder)))?;
    refuse_zeros(folder, key)?;
    if ![KeyCopy::Absent, KeyCopy::Is(key)].contains(&copy_in(folder)) {
        let copy = folder.join(COPY_FILE);
        return Err(format!(
            "{} and {} are not the same any more: the disk has changed one of them, and find-key says which one is good",
            path.display(),
            copy.display()
        )
        .into());
    }
    Ok(key)
}

/// A disk that lost a file gives zeros. With them, what is there reads as noise, and what comes is not masked.
fn refuse_zeros(folder: &Path, key: ObfuscationKey) -> Result<(), String> {
    if !key.is_none() {
        return Ok(());
    }
    let path = folder.join(KEY_FILE);
    Err(format!("{} holds zeros, which mask nothing: {}", path.display(), how_to_mend(folder)))
}

fn how_to_mend(folder: &Path) -> String {
    match copy_in(folder) {
        KeyCopy::Is(_) => format!("copy {} in its place", folder.join(COPY_FILE).display()),
        KeyCopy::Absent | KeyCopy::Damaged => "bring it back from a copy".to_owned(),
    }
}

/// What is beside the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyCopy {
    /// In a folder of before. An empty one counts as none: another program is writing it.
    Absent,
    Is(ObfuscationKey),
    Damaged,
}

fn copy_in(folder: &Path) -> KeyCopy {
    match read_key_file(&folder.join(COPY_FILE)) {
        Ok(None) | Err(KeyFileError::WrongLength { found_bytes: 0, .. }) => KeyCopy::Absent,
        Ok(Some(copy)) if !copy.is_none() => KeyCopy::Is(copy),
        _ => KeyCopy::Damaged,
    }
}

/// Whether the copy says that the disk has changed nothing of this key.
pub fn has_its_copy(folder: &Path, key: ObfuscationKey) -> bool {
    copy_in(folder) == KeyCopy::Is(key)
}

fn write_copy(folder: &Path, key: ObfuscationKey) -> Result<(), String> {
    if has_its_copy(folder, key) {
        return Ok(());
    }
    let path = folder.join(COPY_FILE);
    let written = File::create(&path).and_then(|mut file| {
        file.write_all(key.as_bytes())?;
        file.sync_all()
    });
    written.map_err(|error| format!("{}: {error}", path.display()))
}

/// Puts a key back where it is gone. One that is there stays, and this is an error, that says whether it is the same.
pub fn put_back(folder: &Path, key: ObfuscationKey) -> Result<(), Box<dyn Error>> {
    let path = folder.join(KEY_FILE);
    let there = read_key_file(&path).map_err(|error| match error {
        KeyFileError::WrongLength { .. } if has_its_copy(folder, key) => {
            format!("{error}, and its copy is good: {}", how_to_mend(folder))
        }
        KeyFileError::WrongLength { .. } => {
            format!("{error}: remove it, then say this again, and the key is back")
        }
        error => error.to_string(),
    })?;
    if let Some(there) = there {
        let words = if there == key {
            write_copy(folder, key)?;
            "is there, and it is the key of this: nothing is lost".to_owned()
        } else if has_its_copy(folder, key) {
            format!("was changed by the disk, and its copy is good: {}", how_to_mend(folder))
        } else if there.is_none() {
            "holds zeros, which mask nothing: remove it first".to_owned()
        } else {
            "is there, and it is another key: move what it does not open to a folder of its own"
                .to_owned()
        };
        return Err(format!("{} {words}", path.display()).into());
    }
    let written = File::create_new(&path).and_then(|mut file| {
        file.write_all(key.as_bytes())?;
        file.sync_all()
    });
    written.map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(write_copy(folder, key)?)
}

/// The key of a masked file, when you have the same file in plain, or its start. `None` when it is another file, or has eight bytes at most.
pub fn key_between(masked: impl Read, plain: impl Read) -> io::Result<Option<ObfuscationKey>> {
    let mut masked = start_of(masked)?;
    let plain = start_of(plain)?;
    let (Some(masked_start), Some(plain_start)) = (masked.first_chunk(), plain.first_chunk())
    else {
        return Ok(None);
    };
    let key = key_from(*masked_start, *plain_start);
    masked.truncate(plain.len());
    let is_proved = plain.len() > KEY_BYTES && key.applied_to_file(masked) == plain;
    Ok(is_proved.then_some(key))
}

/// The key that makes these first bytes of those.
pub fn key_from(masked: [u8; KEY_BYTES], plain: [u8; KEY_BYTES]) -> ObfuscationKey {
    ObfuscationKey::from_bytes(array::from_fn(|place| masked[place] ^ plain[place]))
}

fn start_of(file: impl Read) -> io::Result<Vec<u8>> {
    let mut start = Vec::new();
    file.take(COMPARED_BYTES).read_to_end(&mut start)?;
    Ok(start)
}
