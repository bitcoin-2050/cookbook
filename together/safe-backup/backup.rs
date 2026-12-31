//! A folder in one file: compressed, signed, and locked when it goes to the disk of somebody else.

#![allow(dead_code, reason = "each program takes what it needs")]
#![allow(
    deprecated,
    reason = "what the latest `filetime` advises in its place asks for a later Rust than 1.89"
)]

use std::error::Error;
use std::fmt::Display;
use std::fs::{self, DirBuilder, File, Metadata};
use std::io::{self, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::thread::available_parallelism;

use bitcoin2050_primitives::Sha256;
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};
use bitcoin2050_zstd::frame_info::{
    FrameHead, SkippableVariant, frame_head, write_skippable_frame,
};
use bitcoin2050_zstd::parameters::DEFAULT_LONG_DISTANCE_WINDOW_LOG;
use bitcoin2050_zstd::stream::{read::Decoder, write::Encoder};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};
use filetime::{FileTime, set_file_mtime, set_symlink_file_times};
use tar::{Archive, Builder, Entry, Header};

use crate::days::{seconds_now, timestamp_of};
use crate::files::{Readers, named, refuse_if_there, write_new};
use crate::lock::{LockKey, LockedReader, LockedWriter};

/// Ties a signature to the backups of this program. Write your own.
const CONTEXT: &[u8] = b"safe-backup v2";
/// The first bytes of what is signed: whether the archive after it is locked is signed too.
const OPEN_MARK: &[u8; MARK_BYTES] = b"SAFEBAK2";
const LOCKED_MARK: &[u8; MARK_BYTES] = b"SAFELOK2";
/// The first version did not say when a backup was made: an old one passed for the last one.
const MARKS_WITHOUT_A_DATE: [&[u8]; 2] = [b"SAFEBACK", b"SAFELOCK"];
pub const MARK_BYTES: usize = 8;
pub const SHA256_BYTES: usize = 32;
/// How a date is written. In this form, the order of the letters is that of time.
const DATE_MODEL: &str = "2026-12-27T17:31:05Z";
pub const DATE_BYTES: usize = DATE_MODEL.len();
const DAY_BYTES: usize = "2026-12-27".len();
pub const LONGEST_LABEL_BYTES: usize = 200;
pub const SIGNATURE_BYTES: usize = 5_777;
const LONGEST_SEAL_BYTES: usize =
    MARK_BYTES + SHA256_BYTES + DATE_BYTES + LONGEST_LABEL_BYTES + SIGNATURE_BYTES;
/// There are sixteen kinds of parts that other programs skip. This is ours.
const SEAL_VARIANT: u8 = 0;
/// Before what a skippable part holds: its own mark, and its length.
pub const FRAME_HEAD_BYTES: usize = 8;
/// Written once, read for years: this level takes more time than the usual one, and less room.
const LEVEL: i32 = 9;
const PIECE_BYTES: usize = 1 << 16;
/// Of the files that cannot be read, those that are named.
const MOST_NAMES: usize = 20;
/// How `tar` calls the folder that was saved, which has no name in it.
const THE_FOLDER_ITSELF: &str = ".";
/// What `pax` calls the date of an entry.
const DATE_KEY: &str = "mtime";
const NO_LOCK: &str = "this backup is locked: give its lock at the end";
const ANOTHER_RESTORE: &str = "another restore is at work here, or one that was stopped left this. When none is at work, remove it, and start again";
const NOT_OURS: &str = "this is not one of our backups";
const WITHOUT_A_DATE: &str = "the first version of this program made it, and did not sign its date: take it out with that version, and save it again";

/// What is signed. With the SHA-256 of the archive, it stands for every byte of it.
struct Seal {
    is_locked: bool,
    archive_sha256: [u8; SHA256_BYTES],
    /// By the clock of whoever signs, before the first file is read.
    made_at: String,
    label: String,
}

impl Seal {
    fn to_bytes(&self) -> Vec<u8> {
        let mark = if self.is_locked { LOCKED_MARK } else { OPEN_MARK };
        [mark, &self.archive_sha256[..], self.made_at.as_bytes(), self.label.as_bytes()].concat()
    }

    /// The first part of the file: a program that knows nothing of us goes over it, and finds the archive.
    fn to_frame(&self, signature: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        let contents = [&self.to_bytes(), signature].concat();
        Ok(write_skippable_frame(SkippableVariant::new(SEAL_VARIANT)?, &contents)?)
    }
}

/// A backup whose signature is good, and whose every byte is as it was signed.
pub struct CheckedBackup {
    pub label: String,
    /// `2026-12-27T17:31:05Z`
    pub made_at: String,
    pub is_locked: bool,
    /// At the first byte of the archive.
    file: File,
}

impl CheckedBackup {
    /// A backup of last year is as well signed as the last one, and does not know that there is another. You do: `earliest` is the date of the last
    /// one, or its day.
    pub fn refuse_if_older_than(&self, earliest: &Date) -> Result<(), String> {
        let (made_at, Date(earliest)) = (&self.made_at, earliest);
        if made_at < earliest {
            return Err(format!("this is an older backup, made {made_at}, before {earliest}"));
        }
        Ok(())
    }
}

/// `2026-12-27`, or `2026-12-27T17:31:05Z`, in universal time.
pub struct Date(String);

impl Date {
    /// `2026-1-5` would come after the whole of 2026.
    pub fn read(text: &str) -> Result<Self, String> {
        let is_like = |(letter, model): (u8, u8)| {
            if model.is_ascii_digit() { letter.is_ascii_digit() } else { letter == model }
        };
        let is_whole = [DAY_BYTES, DATE_BYTES].contains(&text.len());
        if is_whole && text.bytes().zip(DATE_MODEL.bytes()).all(is_like) {
            return Ok(Self(text.to_owned()));
        }
        Err(format!("{text}: write a date as {}, or {DATE_MODEL}", &DATE_MODEL[..DAY_BYTES]))
    }
}

/// Saves a folder, for whoever finds the file, or for those who have the lock. The backup has its name once it is whole on the disk, and is read
/// back before this returns. Gives the names of those that stay out: tell them to whoever saves.
pub fn save(
    secret_key: &SecretKey,
    folder: &Path,
    backup: &Path,
    label: &str,
    lock: Option<&LockKey>,
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    if label.is_empty() || label.len() > LONGEST_LABEL_BYTES || label.contains(char::is_control) {
        return Err(format!("a label is a line of {LONGEST_LABEL_BYTES} bytes at most").into());
    }
    refuse_if_there(backup)?; // now, and not after an hour of reading
    refuse_if_inside(backup, folder)?;
    let Contents { to_save, left_out } =
        contents_of(folder).map_err(|error| named(backup, &error))?;
    // Whoever reads an open backup reads the folder. A locked one says nothing to anybody.
    let readers = if lock.is_none() { Readers::OwnerOnly } else { Readers::Everybody };
    write_new(backup, readers, |file| {
        let written = write_backup(secret_key, folder, &to_save, file, label, lock);
        written.map_err(|error| io::Error::other(error.to_string()))
    })?;
    if let Err(fault) = check(&secret_key.public_key().to_bytes(), backup) {
        fs::remove_file(backup).ok(); // what matters is the fault of this disk
        return Err(fault.into());
    }
    Ok(left_out)
}

/// Below a folder: what goes in, the folder first, and what stays out.
struct Contents {
    to_save: Vec<PathBuf>,
    /// Pipes, sockets and devices. They hold nothing: the program or the system that made them makes them again.
    left_out: Vec<PathBuf>,
}

/// Every folder, file and link below this one. Each is opened now: whoever may not read one of them hears it at once, with its name, and not in
/// thirty years.
fn contents_of(folder: &Path) -> Result<Contents, String> {
    let (mut to_save, mut left_out, mut faults) = (Vec::new(), Vec::new(), Vec::new());
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let entries = fs::read_dir(&folder).and_then(Iterator::collect::<io::Result<Vec<_>>>);
        let entries = entries.unwrap_or_else(|error| {
            faults.push(named(&folder, &error));
            Vec::new()
        });
        for path in entries.into_iter().map(|entry| entry.path()) {
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_dir() => folders.push(path),
                Ok(metadata) if metadata.is_symlink() => to_save.push(path),
                Ok(metadata) if metadata.is_file() => match File::open(&path) {
                    Ok(_) => to_save.push(path),
                    Err(error) => faults.push(named(&path, &error)),
                },
                Ok(_) => left_out.push(path),
                Err(error) => faults.push(named(&path, &error)),
            }
        }
        to_save.push(folder);
    }
    to_save.sort(); // the same folder gives the same archive
    left_out.sort();
    if faults.is_empty() {
        return Ok(Contents { to_save, left_out });
    }
    let count = faults.len();
    faults.sort();
    faults.truncate(MOST_NAMES);
    if count > MOST_NAMES {
        faults.push(format!("and others that are not named here: {}", count - MOST_NAMES));
    }
    Err(format!("nothing was saved, {count} cannot be read\n{}", faults.join("\n")))
}

fn write_backup(
    secret_key: &SecretKey,
    folder: &Path,
    contents: &[PathBuf],
    file: &mut File,
    label: &str,
    lock: Option<&LockKey>,
) -> Result<(), Box<dyn Error>> {
    let mut seal = Seal {
        is_locked: lock.is_some(),
        archive_sha256: [0; SHA256_BYTES],
        made_at: timestamp_of(seconds_now()),
        label: label.to_owned(),
    };
    // The SHA-256 is known at the end only. Until then, zeros keep its place, and that of the signature.
    file.write_all(&seal.to_frame(&[0; SIGNATURE_BYTES])?)?;
    seal.archive_sha256 = write_hashed(folder, contents, file, lock)?;

    let signature = sign_stateless(&seal.to_bytes(), CONTEXT, secret_key, None)?;
    file.seek(SeekFrom::Start(0))?;
    Ok(file.write_all(&seal.to_frame(signature.as_bytes())?)?)
}

/// Writes the archive at the place where the file is, and gives its SHA-256.
fn write_hashed(
    folder: &Path,
    contents: &[PathBuf],
    file: &mut File,
    lock: Option<&LockKey>,
) -> Result<[u8; SHA256_BYTES], Box<dyn Error>> {
    let hashed = HashedWriter { file: BufWriter::new(file), hasher: Sha256::new() };
    // Packed first, locked next: what is locked does not get smaller.
    let mut hashed = match lock {
        None => write_archive(folder, contents, hashed)?,
        Some(lock) => {
            write_archive(folder, contents, LockedWriter::new(hashed, lock)?)?.finish()?
        }
    };
    hashed.flush()?;
    Ok(hashed.hasher.finalize())
}

/// Writes the compressed archive of `folder` to `output`, and gives `output` back.
fn write_archive<Output: Write>(
    folder: &Path,
    contents: &[PathBuf],
    output: Output,
) -> io::Result<Output> {
    let level = CompressionLevel::new(LEVEL).map_err(io::Error::other)?;
    let mut parameters = CompressionParameters::new(level);
    for parameter in [
        CompressionParameter::Threads(available_parallelism().ok()),
        // A folder often holds the same thing twice, far apart.
        CompressionParameter::LongDistance(Some(DEFAULT_LONG_DISTANCE_WINDOW_LOG)),
    ] {
        parameters.set(parameter).map_err(io::Error::other)?;
    }
    let mut builder = Builder::new(Encoder::with_parameters(output, &parameters));
    for path in contents {
        let name = path.strip_prefix(folder).ok().filter(|name| *name != Path::new(""));
        match add(&mut builder, path, name.unwrap_or(Path::new(THE_FOLDER_ITSELF))) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {} // it was removed meanwhile
            Err(error) => return Err(io::Error::other(named(path, &error))),
        }
    }
    builder.into_inner()?.finish() // `tar` ends the archive, then zstd ends its own
}

/// All is known of an entry before its first byte goes in the archive: what was removed meanwhile leaves nothing there.
fn add(builder: &mut Builder<impl Write>, path: &Path, name: &Path) -> io::Result<()> {
    let is_the_folder = name == Path::new(THE_FOLDER_ITSELF); // you may give it by a link
    let metadata = if is_the_folder { fs::metadata(path)? } else { fs::symlink_metadata(path)? };
    if metadata.is_symlink() {
        let target = fs::read_link(path)?;
        append_date(builder, &metadata)?;
        return builder.append_link(&mut header_of(&metadata), name, target);
    }
    if metadata.is_dir() {
        append_date(builder, &metadata)?;
        return builder.append_data(&mut header_of(&metadata), name, io::empty());
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    append_date(builder, &metadata)?;
    // Another program may be writing at its end. The archive says how long it is before it holds it: what comes later stays out.
    let mut content = file.take(metadata.len());
    builder.append_data(&mut header_of(&metadata), name, &mut content)?;
    if content.limit() > 0 {
        return Err(io::Error::other("it became shorter while it was read: start again"));
    }
    Ok(())
}

fn header_of(metadata: &Metadata) -> Header {
    let mut header = Header::new_gnu();
    header.set_metadata(metadata);
    header
}

/// A header of `tar` counts in seconds. The rest of a date goes in a line before it, that the other programs write and read too (POSIX, `pax`).
fn append_date(builder: &mut Builder<impl Write>, metadata: &Metadata) -> io::Result<()> {
    let date = FileTime::from_last_modification_time(metadata);
    if date.nanoseconds() == 0 || date.unix_seconds() < 0 {
        return Ok(());
    }
    let text = format!("{}.{:09}", date.unix_seconds(), date.nanoseconds());
    builder.append_pax_extensions([(DATE_KEY, text.as_bytes())])
}

fn date_of(entry: &mut Entry<impl Read>) -> io::Result<FileTime> {
    for line in entry.pax_extensions()?.into_iter().flatten() {
        let line = line?;
        let is_a_date = line.key() == Ok(DATE_KEY);
        let date = line.value().ok().filter(|_| is_a_date).and_then(date_in);
        if let Some(date) = date {
            return Ok(date);
        }
    }
    Ok(FileTime::from_unix_time(entry.header().mtime()?.cast_signed(), 0))
}

/// `1766800000.25`: the seconds, then a part of a second.
fn date_in(text: &str) -> Option<FileTime> {
    let (seconds, part) = text.split_once('.')?;
    let nanoseconds = format!("{part:0<9.9}").parse().ok()?;
    Some(FileTime::from_unix_time(seconds.parse().ok()?, nanoseconds))
}

/// Writes to a file, and keeps count of its SHA-256 on the way.
struct HashedWriter<'file> {
    file: BufWriter<&'file mut File>,
    hasher: Sha256,
}

impl Write for HashedWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = self.file.write(bytes)?;
        self.hasher.update(&bytes[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Reads the whole file, and opens nothing: neither `tar` nor zstd sees a byte that was not signed. It asks for no lock: whoever keeps a copy for
/// you can check it.
pub fn check(public_key: &[u8], backup: &Path) -> Result<CheckedBackup, String> {
    let in_backup = |error: &dyn Display| named(backup, error);
    let mut file = File::open(backup).map_err(|error| in_backup(&error))?;
    let (seal, signature) = read_signed_part(&mut file).map_err(|error| in_backup(&error))?;
    verify(&seal.to_bytes(), &signature, CONTEXT, public_key)
        .map_err(|error| in_backup(&error.explanation()))?;

    let archive_start = file.stream_position().map_err(|error| in_backup(&error))?;
    let archive_sha256 = sha256_of(&mut file).map_err(|error| in_backup(&error))?;
    if archive_sha256 != seal.archive_sha256 {
        return Err(in_backup(&"some of its bytes have changed: take another copy"));
    }
    file.seek(SeekFrom::Start(archive_start)).map_err(|error| in_backup(&error))?;
    let Seal { is_locked, made_at, label, .. } = seal;
    Ok(CheckedBackup { label, made_at, is_locked, file })
}

/// What was signed, and its signature, not verified yet.
fn read_signed_part(file: &mut File) -> io::Result<(Seal, Vec<u8>)> {
    let head = read_at_most(file, FRAME_HEAD_BYTES)?;
    let part_bytes = match frame_head(&head) {
        Ok(FrameHead::Skippable { variant, user_data_bytes })
            if variant.value() == SEAL_VARIANT && user_data_bytes <= LONGEST_SEAL_BYTES =>
        {
            user_data_bytes
        }
        _ => return Err(io::Error::other(NOT_OURS)),
    };
    let contents = read_at_most(file, part_bytes)?;
    if MARKS_WITHOUT_A_DATE.iter().any(|mark| contents.starts_with(mark)) {
        return Err(io::Error::other(WITHOUT_A_DATE));
    }
    let is_whole = contents.len() == part_bytes;
    let found = is_whole.then(|| seal_and_signature(&contents)).flatten();
    found.ok_or_else(|| io::Error::other(NOT_OURS))
}

fn seal_and_signature(contents: &[u8]) -> Option<(Seal, Vec<u8>)> {
    let (sealed, signature) = contents.split_last_chunk::<SIGNATURE_BYTES>()?;
    let (mark, sealed) = sealed.split_first_chunk::<MARK_BYTES>()?;
    if mark != OPEN_MARK && mark != LOCKED_MARK {
        return None;
    }
    let (archive_sha256, sealed) = sealed.split_first_chunk()?;
    let (made_at, label) = str::from_utf8(sealed).ok()?.split_at_checked(DATE_BYTES)?;
    let seal = Seal {
        is_locked: mark == LOCKED_MARK,
        archive_sha256: *archive_sha256,
        made_at: made_at.to_owned(),
        label: label.to_owned(),
    };
    Some((seal, signature.to_vec()))
}

fn read_at_most(file: &mut File, bytes: usize) -> io::Result<Vec<u8>> {
    let mut read = Vec::with_capacity(bytes);
    file.take(bytes as u64).read_to_end(&mut read)?;
    Ok(read)
}

fn sha256_of(file: &mut File) -> io::Result<[u8; SHA256_BYTES]> {
    let mut hasher = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let count = file.read(&mut piece)?;
        if count == 0 {
            return Ok(hasher.finalize());
        }
        hasher.update(&piece[..count]);
    }
}

/// The folder has its name once everything is in it.
pub fn restore(backup: CheckedBackup, folder: &Path, lock: Option<&LockKey>) -> Result<(), String> {
    restore_part(backup, Path::new(THE_FOLDER_ITSELF), folder, lock)
}

/// One file of the backup alone, or one folder, with what is in it. `name` is its path below the folder that was saved.
pub fn restore_part(
    backup: CheckedBackup,
    name: &Path,
    folder: &Path,
    lock: Option<&LockKey>,
) -> Result<(), String> {
    if backup.is_locked && lock.is_none() {
        return Err(NO_LOCK.to_owned());
    }
    refuse_if_there(folder)?;
    let unfinished = beside(folder)?;
    // Whoever makes it is alone there: of two restores at once, the second one does not touch what the first one takes out.
    make_private(&unfinished).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => named(&unfinished, &ANOTHER_RESTORE),
        _ => named(folder, &error),
    })?;
    let restored = archive_of(backup, lock)
        .and_then(|archive| take_out(archive, name, &unfinished))
        .and_then(|()| fs::rename(&unfinished, folder));
    restored.map_err(|error| {
        fs::remove_dir_all(&unfinished).ok(); // the first error is the one to tell
        named(folder, &first_cause(&error))
    })
}

/// What the backup holds, as paths below the folder that was saved.
pub fn names_in(backup: CheckedBackup, lock: Option<&LockKey>) -> io::Result<Vec<PathBuf>> {
    let mut archive = Archive::new(Decoder::new(archive_of(backup, lock)?));
    archive.entries()?.map(|entry| Ok(entry?.path()?.into_owned())).collect()
}

fn archive_of(backup: CheckedBackup, lock: Option<&LockKey>) -> io::Result<Box<dyn Read>> {
    match (backup.is_locked, lock) {
        (false, _) => Ok(Box::new(backup.file)),
        (true, Some(lock)) => Ok(Box::new(LockedReader::new(backup.file, lock)?)),
        (true, None) => Err(io::Error::other(NO_LOCK)),
    }
}

/// The name of a file may hold the end of a line, or letters that draw on a terminal: they are written `\n` or `\u{1b}`, and `take` knows it so.
pub fn shown(name: &Path) -> String {
    let in_letters = |letter: char| {
        if letter.is_control() { letter.escape_default().to_string() } else { letter.to_string() }
    };
    name.to_string_lossy().chars().map(in_letters).collect()
}

/// `tar` says that it cannot go on. What it met is further down.
fn first_cause(error: &io::Error) -> String {
    let mut cause: &dyn Error = error;
    while let Some(deeper) = cause.source() {
        cause = deeper;
    }
    cause.to_string()
}

/// Nobody else looks into it before its own rights are there.
fn make_private(folder: &Path) -> io::Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut, reason = "Windows gives it the rights of its folder"))]
    let mut private = DirBuilder::new();
    #[cfg(unix)]
    private.mode(0o700);
    private.create(folder)
}

fn take_out(archive: impl Read, wanted: &Path, folder: &Path) -> io::Result<()> {
    let wanted = wanted.strip_prefix(".").unwrap_or(wanted);
    let mut archive = Archive::new(Decoder::new(archive));
    let (mut folders, mut is_there) = (Vec::new(), false);
    for entry in archive.entries()? {
        let mut entry = entry?;
        let name = entry.path()?.into_owned();
        if !name.starts_with(wanted) && !Path::new(&shown(&name)).starts_with(wanted) {
            continue;
        }
        is_there = true;
        let modified = date_of(&mut entry)?;
        if entry.header().entry_type().is_dir() {
            folders.push((name, modified, entry));
        } else if entry.unpack_in(folder)? {
            set_symlink_file_times(folder.join(name), modified, modified)?; // that of a link too
        }
    }
    if !is_there {
        return Err(io::Error::other(named(wanted, &"the backup holds nothing of this name")));
    }
    // Their rights and their dates come last, from the deepest up: a file that is written in a folder changes its date.
    folders.sort_by(|(left, ..), (right, ..)| right.cmp(left));
    for (name, modified, mut entry) in folders {
        if !entry.unpack_in(folder)? {
            continue; // a name that leads out of the folder: we never write one
        }
        let path = folder.join(name);
        // `tar` does it for all of them but the first.
        #[cfg(unix)]
        fs::set_permissions(&path, PermissionsExt::from_mode(entry.header().mode()? & 0o777))?;
        set_file_mtime(&path, modified)?;
    }
    // `tar` stops at its own end, just before the checksum of zstd: the disk may have failed since the check.
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    Ok(())
}

/// The backup would hold itself.
fn refuse_if_inside(backup: &Path, folder: &Path) -> Result<(), String> {
    let folder = folder.canonicalize().map_err(|error| named(folder, &error))?;
    let place = folder_of(backup);
    let place = place.canonicalize().map_err(|error| named(place, &error))?;
    if place.starts_with(folder) {
        return Err(named(backup, &"put the backup outside of the folder"));
    }
    Ok(())
}

fn folder_of(path: &Path) -> &Path {
    path.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn beside(path: &Path) -> Result<PathBuf, String> {
    let mut name = path.file_name().ok_or_else(|| named(path, &"this is not a name"))?.to_owned();
    name.push(".unfinished");
    Ok(path.with_file_name(name))
}
