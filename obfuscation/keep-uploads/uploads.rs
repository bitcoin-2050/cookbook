//! Files that strangers send, masked on the disk, so that no antivirus takes one away from under your program.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_obfuscation::{ObfuscatedReader, ObfuscatedWriter, ObfuscationKey};
use bitcoin2050_primitives::{Sha256, hex};

use crate::key::{KEY_FILE, KNOWN_STARTS, key_between, key_from, key_of, key_of_new};
use crate::new_file::{NewFile, named, remove_abandoned};

const PIECE_BYTES: usize = 64 * 1024;
/// What is shorter does not go through the whole key, and proves nothing of it.
const KEY_BYTES: u64 = 8;
/// To know whether the key is good, the smallest of the first uploads that the system names are read again.
const LOOKED_AT: usize = 100;
const READ_AGAIN: usize = 3;

/// Share it between your threads: each upload has a file of its own.
#[derive(Debug)]
pub struct Uploads {
    folder: PathBuf,
    key: ObfuscationKey,
}

impl Uploads {
    /// Makes the folder and draws its key, the first time. In a folder that has files, a new key would turn them all into noise: one that
    /// is not there is lost, and has to be found.
    pub fn open(folder: &Path) -> Result<Self, Box<dyn Error>> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        // The uploads that a crash cut. One that is still coming, to another program, is locked and stays.
        remove_abandoned(folder)?;
        // The files before the key: another program may start now, and it writes the key first.
        let names = uploads_in(folder)?;
        let key = if names.is_empty() { key_of_new(folder)? } else { key_of(folder)? };
        let uploads = Self { folder: folder.to_owned(), key };
        uploads.refuse_a_damaged_key(names)?;
        Ok(uploads)
    }

    /// With a key that the disk has changed, what comes would be masked apart from all that is there. One upload that is right proves the key. One alone
    /// that is wrong was damaged itself, more likely than the key: it can be sent again.
    fn refuse_a_damaged_key(&self, mut names: Vec<String>) -> Result<(), Box<dyn Error>> {
        names.truncate(LOOKED_AT);
        let sized = names.into_iter().filter_map(|name| {
            let size_bytes = fs::metadata(self.folder.join(&name)).ok()?.len();
            (size_bytes >= KEY_BYTES).then_some((size_bytes, name))
        });
        let mut sized: Vec<(u64, String)> = sized.collect();
        sized.sort();
        let mut wrong = 0;
        for (_, name) in sized.iter().take(READ_AGAIN) {
            if self.take(name, io::sink()).is_ok() {
                return Ok(());
            }
            wrong += 1;
        }
        if wrong < 2 {
            return Ok(());
        }
        let key_file = self.folder.join(KEY_FILE);
        Err(format!("{} is not the key of what is here: bring it back from a copy, or remove it and find the good one with `find-key`", key_file.display()).into())
    }

    /// The same for a folder that must be there: a name typed wrong makes nothing.
    pub fn of_before(folder: &Path) -> Result<Self, Box<dyn Error>> {
        fs::read_dir(folder).map_err(|error| named(folder, &error))?;
        Ok(Self { folder: folder.to_owned(), key: key_of(folder)? })
    }

    /// Keeps what `upload` gives, as it comes, and says its name. The same file sent twice is kept once.
    pub fn add(&self, upload: impl Read) -> io::Result<String> {
        let mut file = NewFile::create_private(&self.folder.join("upload"))?;
        let name = copy_and_hash(upload, ObfuscatedWriter::new(&mut file, self.key))?;
        file.set_name(&self.folder.join(&name));
        // One that is there already has the same content, or was damaged by the disk: this one is good.
        file.replace()?;
        Ok(name)
    }

    /// Writes the file that has this name, and compares it with its name at the end. Other programs write a SHA-256 in capitals: it is the same name.
    pub fn take(&self, name: &str, output: impl Write) -> io::Result<()> {
        let name = &name.to_ascii_lowercase();
        if !is_name(name) {
            return Err(io::Error::other(format!("{name}: a name is 64 digits, from 0 to f")));
        }
        let path = self.folder.join(name);
        let file = File::open(&path).map_err(|error| named(&path, &error))?;
        if copy_and_hash(ObfuscatedReader::new(file, self.key), output)? != *name {
            let reason = "the disk has changed it, or this is another key";
            return Err(named(&path, &io::Error::other(reason)));
        }
        Ok(())
    }
}

/// Gives the SHA-256 of what it copied: the name of a file says what must be in it.
fn copy_and_hash(mut source: impl Read, mut target: impl Write) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = source.read(&mut piece)?;
        if read == 0 {
            return Ok(hex::encode(&hasher.finalize()));
        }
        hasher.update(&piece[..read]);
        target.write_all(&piece[..read])?;
    }
}

/// Finds the key that a folder has lost. A picture, a PDF or an archive among the files is enough: its first eight bytes are known, and its name says
/// whether the key is the right one. If there is none, `original` helps: any file of the folder, that a customer sent and still has.
pub fn find_key(folder: &Path, original: Option<&Path>) -> Result<ObfuscationKey, Box<dyn Error>> {
    let mut names = uploads_in(folder)?;
    if let Some(path) = original {
        let open = || File::open(path).map_err(|error| named(path, &error));
        let name = copy_and_hash(open()?, io::sink())?;
        let masked = File::open(folder.join(&name))
            .map_err(|_| format!("{}: this file is not in the folder", path.display()))?;
        let key = key_between(masked, open()?)?;
        if let Some(key) = key.filter(|key| *key != ObfuscationKey::NONE) {
            return Ok(key);
        }
    }
    // The key may be there, and good: it is then the first to be tried.
    let there = key_of(folder).ok();
    // The small files first: each is read many times.
    names.sort_by_cached_key(|name| fs::metadata(folder.join(name)).map_or(0, |file| file.len()));
    for name in names {
        let masked = || File::open(folder.join(&name)).map_err(|error| named(folder, &error));
        let mut start = [0; 8];
        // A file that is shorter than a key says nothing of it: an empty one is right with every key.
        if masked()?.read_exact(&mut start).is_err() {
            continue;
        }
        let starts = KNOWN_STARTS.iter().map(|known| key_from(start, *known));
        for key in there.into_iter().chain(starts) {
            // Somebody put a file here in plain, under its own name: it says nothing of the key.
            if key == ObfuscationKey::NONE {
                continue;
            }
            if copy_and_hash(ObfuscatedReader::new(masked()?, key), io::sink())? == name {
                return Ok(key);
            }
        }
    }
    Err("no file here begins as those that are known: give one of them as it was sent".into())
}

fn uploads_in(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        names.extend(entry?.file_name().into_string().ok().filter(|name| is_name(name)));
    }
    Ok(names)
}

/// The names come back from outside: `../../` in one would leave the folder.
fn is_name(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
