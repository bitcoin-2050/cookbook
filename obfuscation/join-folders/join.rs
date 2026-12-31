//! Brings the masked files of one folder into another that has a key of its own. Nothing is ever plain on the disk.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::{self, Display};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use bitcoin2050_obfuscation::{ObfuscatedReader, ObfuscatedWriter, ObfuscationKey};
use bitcoin2050_primitives::{Sha256, hex};

use crate::key::{COPY_FILE, KEY_FILE, KNOWN_STARTS, has_its_copy, key_of, key_of_new};
use crate::new_file::{NewFile, is_inside, is_unfinished, named, remove_abandoned};

const PIECE_BYTES: usize = 64 * 1024;
/// What is looked at to say whether a file is masked.
const START_BYTES: u64 = 64 * 1024;
/// A mask comes back every eight bytes.
const MASK_BYTES: usize = 8;
/// A bad key opens none of them: the smallest ones say it as well as ninety thousand.
const READ_FOR_A_PROOF: usize = 100;
/// Twelve bytes at random read as a text once in a hundred thousand. A shorter text says nothing.
const SHORTEST_TEXT_BYTES: usize = 12;
/// Under this name, `serve-videos` keeps 32 bytes at random, always masked: nothing else says so.
const SECRET_OF_THE_LINKS: &str = "links.secret";
/// How more files begin, whatever follows. `KNOWN_STARTS` has whole keys: these are shorter, or have something else in the middle.
const SHORT_STARTS: [&[u8]; 18] = [
    b"\xff\xd8\xff",     // JPEG, that of a telephone too
    b"\x1f\x8b\x08",     // gzip
    b"\x28\xb5\x2f\xfd", // zstd
    b"\xfd7zXZ\x00",
    b"BZh",
    b"7z\xbc\xaf\x27\x1c",
    b"Rar!\x1a\x07",
    b"PK\x03\x04",
    b"%PDF-",
    b"GIF8",
    b"RIFF",    // WebP, WAV, AVI
    b"II*\x00", // TIFF, and the raw photos of many cameras
    b"MM\x00*",
    b"\x1a\x45\xdf\xa3", // WebM, MKV
    b"OggS",
    b"ID3", // MP3
    b"SQLite format 3\x00",
    b"shared-log ",
];
/// Behind the length of the first part: MP4, MOV, HEIC.
const FILM_MARK: &[u8] = b"ftyp";

const NOT_MASKED: &str = "not masked, copy it yourself";
const READS_BOTH_WAYS: &str =
    "it reads with a mask and without one: look at it, and copy it yourself";
const NOBODY_CAN_TELL: &str =
    "nobody can tell whether it is masked: look at it, and start again with --masked if it is";
const NOT_ITS_NAME: &str = "it is not what its name says: the disk has changed it, or the key. To copy it as it is, start again with --masked";
const NOT_PROVED: &str =
    "copied, and nothing proves that it was masked: open the copy, then remove this one yourself";

/// What becomes of the files of the first folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Originals {
    /// They are only read.
    Keep,
    /// Each goes away once its copy was read again and found the same: this takes the room of one file more, and not of all. One that nothing proves
    /// to be masked stays.
    Remove,
}

/// Whether there is a mask to take off. Without one, what comes out is noise, and the file is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mask {
    /// The file reads once it is taken off, and not before.
    Proved,
    /// The file reads as it is.
    Absent,
    /// A short file, or one that is compressed or encrypted in a way that we do not know. With the words that say so.
    Unknown(&'static str),
}

/// What becomes of a file of which nobody can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doubtful {
    Leave,
    AreMasked,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Joined {
    pub copied: usize,
    pub already_there: usize,
    /// What was left where it is, each with its reason: another file has this name, or it is a link, or it was never masked, or nobody can tell.
    pub left_out: Vec<String>,
}

impl Display for Joined {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { copied, already_there, left_out } = self;
        let left_out = left_out.len();
        write!(formatter, "copied: {copied}, there already: {already_there}, left out: {left_out}")
    }
}

/// Stopped at any moment, it goes on when it is started again.
pub fn join(from: &Path, into: &Path, originals: Originals) -> Result<Joined, Box<dyn Error>> {
    join_with(from, into, originals, Doubtful::Leave)
}

/// The same, once you have looked at the files that `join` has left out because nobody can tell, and know that they are masked. They are copied, and
/// stay in the first folder too.
pub fn join_as_masked(
    from: &Path,
    into: &Path,
    originals: Originals,
) -> Result<Joined, Box<dyn Error>> {
    join_with(from, into, originals, Doubtful::AreMasked)
}

fn join_with(
    from: &Path,
    into: &Path,
    originals: Originals,
    doubtful: Doubtful,
) -> Result<Joined, Box<dyn Error>> {
    if is_inside(into, from)? {
        return Err(format!("{} is inside {}", into.display(), from.display()).into());
    }
    fs::create_dir_all(into).map_err(|error| named(into, &error))?;
    remove_what_a_stop_left(into)?;
    let mut joined = Joined::default();
    let names = files_under(from, &mut joined.left_out)?;
    let key_path = from.join(KEY_FILE);
    if !key_path.try_exists()? {
        return Err(format!("{}: no such key", key_path.display()).into());
    }
    let from_key = key_of(from)?;
    refuse_an_unproved_key(from, &names, from_key)?;
    let there = files_under(into, &mut Vec::new())?;
    let into_key = if there.is_empty() { key_of_new(into)? } else { key_of(into)? };
    refuse_an_unproved_key(into, &there, into_key)?;

    for name in names {
        let (source, target) = (from.join(&name), into.join(&name));
        let mask = mask_of(&source, from_key)?;
        let refusal = match (mask, doubtful) {
            (Mask::Absent, _) => Some(NOT_MASKED),
            (Mask::Unknown(reason), Doubtful::Leave) => Some(reason),
            _ => None,
        };
        if let Some(reason) = refusal {
            // Without a mask to take off, it would come out as noise.
            joined.left_out.push(format!("{}: {reason}", source.display()));
            continue;
        }
        if !target.try_exists()? {
            copy(&source, from_key, &target, into_key)?;
            joined.copied += 1;
        } else if is_same(&source, from_key, &target, into_key)? {
            joined.already_there += 1;
        } else if mask == Mask::Proved && !is_what_its_name_says(&target, into_key)? {
            // An upload that the disk has damaged there, or that was copied with a bad key.
            copy_over(&source, from_key, &target, into_key)?;
            joined.copied += 1;
        } else {
            joined.left_out.push(format!("{}: another file has this name", target.display()));
            continue;
        }
        if mask != Mask::Proved {
            joined.left_out.push(format!("{}: {NOT_PROVED}", source.display()));
        } else if originals == Originals::Remove {
            remove_once_same(&source, from_key, &target, into_key)?;
        }
    }
    Ok(joined)
}

/// With a key of which the disk has changed one bit, what is copied is noise, and the good file goes away with the first folder. The copy of the key says that
/// it is good; in a folder of before, that has none, one upload does, whose name is the SHA-256 of what is in it. How a file begins is not enough: the bit
/// may be behind.
fn refuse_an_unproved_key(
    folder: &Path,
    names: &[PathBuf],
    key: ObfuscationKey,
) -> Result<(), Box<dyn Error>> {
    if names.is_empty() || has_its_copy(folder, key) {
        return Ok(());
    }
    let mut uploads = Vec::new();
    for path in names.iter().map(|name| folder.join(name)) {
        let size_bytes = fs::metadata(&path).map_err(|error| named(&path, &error))?.len();
        // What is shorter than the mask does not go through all of it.
        if size_bytes >= MASK_BYTES as u64 && name_of_an_upload(&path).is_some() {
            uploads.push((size_bytes, path));
        }
    }
    uploads.sort();
    for (_, path) in uploads.iter().take(READ_FOR_A_PROOF) {
        if is_what_its_name_says(path, key)? {
            return Ok(());
        }
    }
    let (key_file, copy) = (folder.join(KEY_FILE), folder.join(COPY_FILE));
    let (key_file, copy) = (key_file.display(), copy.display());
    Err(format!("nothing proves that {key_file} is the key of what is beside it. Open one of these files: if it reads, copy {key_file} as {copy}, and start again").into())
}

/// Removes a file of the first folder, once its copy was read again in the second one: a disk that fails may give back something else than what it took.
pub fn remove_once_same(
    source: &Path,
    source_key: ObfuscationKey,
    target: &Path,
    target_key: ObfuscationKey,
) -> io::Result<()> {
    if !is_same(source, source_key, target, target_key)? {
        let reason = format!("this copy does not read as {}, which stays", source.display());
        return Err(named(target, &io::Error::other(reason)));
    }
    fs::remove_file(source).map_err(|error| named(source, &error))
}

/// Half a file, for each time that a join was stopped, in whatever folder it was. What another program writes now is held, and stays.
fn remove_what_a_stop_left(folder: &Path) -> io::Result<()> {
    remove_abandoned(folder)?;
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let entry = entry.map_err(|error| named(folder, &error))?;
        if entry.file_type()?.is_dir() {
            remove_what_a_stop_left(&entry.path())?;
        }
    }
    Ok(())
}

/// A picture, a table or a text reads as it is when it was never masked, and once the mask is off when it was. Of a few letters, or of bytes that look
/// like chance both ways, nobody can tell, unless the name does.
fn mask_of(path: &Path, key: ObfuscationKey) -> io::Result<Mask> {
    if path.file_name().is_some_and(|name| name == SECRET_OF_THE_LINKS) {
        return Ok(Mask::Proved);
    }
    let name = name_of_an_upload(path);
    if let Some(name) = name {
        // Its name is the SHA-256 of what the customer sent.
        let open = || File::open(path).map_err(|error| named(path, &error));
        if sha256_of(ObfuscatedReader::new(open()?, key))? == name {
            return Ok(Mask::Proved);
        }
        if sha256_of(open()?)? == name {
            return Ok(Mask::Absent);
        }
    }
    let in_file = |error: io::Error| named(path, &error);
    let mut start = Vec::new();
    let file = File::open(path).map_err(in_file)?;
    file.take(START_BYTES).read_to_end(&mut start).map_err(in_file)?;
    let plain = key.applied_to_file(start.clone());
    Ok(match (reads(&start), reads(&plain)) {
        _ if start.is_empty() => Mask::Proved, // there is nothing to take off
        (true, false) => Mask::Absent,
        // Neither content is the one of its name, however well it begins.
        _ if name.is_some() => Mask::Unknown(NOT_ITS_NAME),
        (false, true) => Mask::Proved,
        _ if is_text(&start) && is_text(&plain) => Mask::Unknown(READS_BOTH_WAYS),
        _ => Mask::Unknown(NOBODY_CAN_TELL),
    })
}

/// The other files have a name that says nothing.
fn is_what_its_name_says(path: &Path, key: ObfuscationKey) -> io::Result<bool> {
    let Some(name) = name_of_an_upload(path) else { return Ok(true) };
    let file = File::open(path).map_err(|error| named(path, &error))?;
    Ok(sha256_of(ObfuscatedReader::new(file, key))? == name)
}

/// 64 digits, that `keep-uploads` gives to what it has masked.
fn name_of_an_upload(path: &Path) -> Option<&str> {
    let name = path.file_name()?.to_str()?;
    let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    (name.len() == 64 && name.bytes().all(is_digit)).then_some(name)
}

fn sha256_of(mut content: impl Read) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = content.read(&mut piece)?;
        if read == 0 {
            return Ok(hex::encode(&hasher.finalize()));
        }
        hasher.update(&piece[..read]);
    }
}

/// Whether these first bytes of a file say something. A mask that is still on, or that is taken off a file that never had it, leaves nothing of this.
fn reads(start: &[u8]) -> bool {
    KNOWN_STARTS.iter().any(|known| start.starts_with(known))
        || SHORT_STARTS.iter().any(|known| start.starts_with(known))
        || start.get(4..).is_some_and(|start| start.starts_with(FILM_MARK))
        || (start.len() >= SHORTEST_TEXT_BYTES && is_text(start))
        || has_many_zeros(start)
}

fn is_text(start: &[u8]) -> bool {
    let is_whole = match str::from_utf8(start) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none(), // the last letter is cut
    };
    is_whole && !start.iter().any(|byte| byte.is_ascii_control() && !byte.is_ascii_whitespace())
}

/// Tables, sounds, drawings and programs are full of zeros, and a mask turns each into a byte of its own. A third of the bytes, or all those under one
/// turn of the mask: chance would have to find the key, or most of it.
fn has_many_zeros(start: &[u8]) -> bool {
    let (turns, _) = start.as_chunks::<MASK_BYTES>();
    let zeros: usize = start.iter().map(|byte| usize::from(*byte == 0)).sum();
    turns.contains(&[0; MASK_BYTES])
        || (start.len() >= SHORTEST_TEXT_BYTES && zeros > start.len() / 3)
}

/// The files of a folder and of those in it, by their names from the first one. The key is not one of them, nor what a program that was
/// stopped left.
fn files_under(folder: &Path, left_out: &mut Vec<String>) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(inside) = folders.pop() {
        let place = folder.join(&inside);
        for entry in fs::read_dir(&place).map_err(|error| named(&place, &error))? {
            let entry = entry.map_err(|error| named(&place, &error))?;
            let (name, kind) = (inside.join(entry.file_name()), entry.file_type()?);
            let is_key = inside.as_os_str().is_empty()
                && entry.file_name().to_string_lossy().starts_with(KEY_FILE);
            if kind.is_dir() {
                folders.push(name);
            } else if !kind.is_file() {
                left_out.push(format!("{}: not a file, copy it yourself", entry.path().display()));
            } else if !is_key && !is_unfinished(&name) {
                files.push(name);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn copy(
    source: &Path,
    source_key: ObfuscationKey,
    target: &Path,
    target_key: ObfuscationKey,
) -> io::Result<()> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
    }
    let metadata = fs::metadata(source).map_err(|error| named(source, &error))?;
    let file = NewFile::create_like(target, &metadata)?;
    with_the_other_mask(source, source_key, file, target_key)?.keep()
}

/// The same, in the place of a file that is there.
fn copy_over(
    source: &Path,
    source_key: ObfuscationKey,
    target: &Path,
    target_key: ObfuscationKey,
) -> io::Result<()> {
    let metadata = fs::metadata(source).map_err(|error| named(source, &error))?;
    let file = NewFile::again(target, &metadata)?;
    with_the_other_mask(source, source_key, file, target_key)?.replace()
}

/// The mask comes off as the file is read, and the other goes on as it is written.
fn with_the_other_mask(
    source: &Path,
    source_key: ObfuscationKey,
    mut file: NewFile,
    target_key: ObfuscationKey,
) -> io::Result<NewFile> {
    let in_source = |error: io::Error| named(source, &error);
    let original = File::open(source).map_err(in_source)?;
    let modified = original.metadata()?.modified()?;
    let mut plain = ObfuscatedReader::new(original, source_key);
    io::copy(&mut plain, &mut ObfuscatedWriter::new(&mut file, target_key)).map_err(in_source)?;
    file.file().set_modified(modified)?;
    Ok(file)
}

fn is_same(
    one: &Path,
    one_key: ObfuscationKey,
    other: &Path,
    other_key: ObfuscationKey,
) -> io::Result<bool> {
    let open = |path: &Path| File::open(path).map_err(|error| named(path, &error));
    let (one_file, other_file) = (open(one)?, open(other)?);
    if one_file.metadata()?.len() != other_file.metadata()?.len() {
        return Ok(false);
    }
    let mut one_plain = ObfuscatedReader::new(one_file, one_key);
    let mut other_plain = ObfuscatedReader::new(other_file, other_key);
    loop {
        let piece = next_piece(&mut one_plain).map_err(|error| named(one, &error))?;
        if piece != next_piece(&mut other_plain).map_err(|error| named(other, &error))? {
            return Ok(false);
        }
        if piece.is_empty() {
            return Ok(true);
        }
    }
}

fn next_piece(plain: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut piece = Vec::with_capacity(PIECE_BYTES);
    plain.take(PIECE_BYTES as u64).read_to_end(&mut piece)?;
    Ok(piece)
}
