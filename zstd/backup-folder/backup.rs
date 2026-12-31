//! Backups that go to somebody else's disk: compressed, then sealed. Not even the server that makes them can open them again.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread::available_parallelism;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_zstd::parameters::DEFAULT_LONG_DISTANCE_WINDOW_LOG;
use bitcoin2050_zstd::stream::{read::Decoder, write::Encoder};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};
use zeroize::Zeroizing;

use crate::days::{date_and_time_of, seconds_now};
use crate::key_files::{KeptFile, new_key, read_key, with_a_check, without_its_check};
use crate::new_file::{NewFile, named, refuse_if_others_read, wait_for, with_ending};
use crate::sealed::{
    ADDED_BYTES, Archive, BRANCH_SALT_BYTES, Direction, KEY_BYTES, Nowhere, PairingKey, Saved,
    Sealer,
};

/// The first bytes of a backup. Another file given by mistake is told apart.
const MARK: &[u8; 8] = b"backup 2";
/// Behind the mark: which key of the server made the backup, then what it drew at random.
const NUMBER_BYTES: usize = 4;
/// The backup is sealed in pieces, so that a small computer opens it. The key changes after that many, a gigabyte.
const PIECE_BYTES: usize = 1 << 20;
const PIECES_PER_KEY: u32 = 1_024;

/// What GNU `tar` ends with when a file changed or left while it was read, and for nothing else: a file that it cannot read is 2.
const FILES_CHANGED: i32 = 1;

const CUT: &str = "the end of this backup is missing";
const CHANGED: &str = "this backup was changed";

/// What a sealed piece holds, told by its first byte. In this one, when the backup was made, and of what.
const ABOUT: u8 = 0;
const MORE: u8 = 1;
/// Without it, nobody would see that the end was taken away.
const LAST: u8 = 2;

/// Makes two files. `home` opens every backup: keep it away from the server. `server` only makes new ones, and its key goes forward.
pub fn new_keys(home: &Path, server: &Path) -> Result<(), Box<dyn Error>> {
    let mut file = NewFile::create_private(server)?;
    let key = new_key(home)?;
    let pair = key.mark().ok_or("no mark for this key")?;
    file.write_all(&with_a_check(&ServerKey { pair, line: first_line(&key)? }.to_bytes()))?;
    Ok(file.keep()?)
}

/// One key for each backup, from the first to the last.
fn first_line(home: &PairingKey) -> Result<Saved, &'static str> {
    home.start(Direction::FromDevice, 1).ok_or("no first key")
}

/// What the server has: the mark of its pair of keys, that never changes, and the key of the next backup.
struct ServerKey {
    pair: [u8; KEY_BYTES],
    line: Saved,
}

impl ServerKey {
    fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
        let written = Zeroizing::new(fs::read(path).map_err(|error| named(path, &error))?);
        // One bit that the disk has lost would seal the backups under a key that nobody has at home.
        let bytes = without_its_check(&written).unwrap_or_default();
        if bytes.len() == KEY_BYTES {
            let advice =
                "this is the key of home, that opens everything: a server needs the other one";
            return Err(format!("{}: {advice}", path.display()).into());
        }
        let parts = bytes.split_first_chunk();
        let key = parts.and_then(|(pair, line)| {
            Some(Self { pair: *pair, line: Saved::from_bytes(line).ok()? })
        });
        let key = key.ok_or_else(|| format!("{}: this is no key of a server", path.display()))?;
        refuse_if_others_read(path, "key")?;
        Ok(key)
    }

    fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let line = self.line.to_bytes();
        let mut bytes = Zeroizing::new(Vec::with_capacity(KEY_BYTES + line.len()));
        bytes.extend(self.pair.iter().chain(line.iter()));
        bytes
    }

    /// Gives the key of this backup. When it comes back the file holds the next one alone, and nobody goes from it to this one.
    fn take(path: &Path) -> Result<Saved, Box<dyn Error>> {
        // For an instant: two backups that begin together do not write this file at once.
        let _turn = wait_for(&with_ending(path, ".lock"))?;
        let mut key = Self::read(path)?;
        let of_this_backup = key.line.clone();
        let next = of_this_backup.next_number().checked_add(1);
        next.and_then(|next| key.line.move_to(next))
            .ok_or("this key is worn out: make new ones")?;
        KeptFile(path.to_owned())
            .replace_with(&key.to_bytes())
            .map_err(|error| named(path, &error))?;
        Ok(of_this_backup)
    }
}

/// What `tar` found in a folder where somebody may be at work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Files {
    AsTheyWere,
    /// Some changed or left while `tar` read them, and it has named them. All the others are whole in the backup.
    SomeChanged,
}

/// Their exit codes do not say the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tar {
    Gnu,
    /// It ends with 1 for a file that it cannot read too.
    Another,
}

impl Tar {
    fn of_this_computer() -> Self {
        let said = Command::new("tar").arg("--version").output();
        let is_gnu = said.is_ok_and(|said| said.stdout.starts_with(b"tar (GNU tar)"));
        if is_gnu { Self::Gnu } else { Self::Another }
    }
}

/// Saves the files of a folder. Gives the size of the backup, and whether a file changed meanwhile: it costs no backup, or a folder where somebody works
/// at night would never have one.
pub fn save_files_of(
    folder: &Path,
    server_key: &Path,
    backup: &Path,
) -> Result<(u64, Files), Box<dyn Error>> {
    let mut command = Command::new("tar");
    command.args(["-cf", "-", "-C"]).arg(folder).arg(".");
    let what = folder.to_string_lossy();
    save_files_from(Tar::of_this_computer(), &mut command, &what, server_key, backup)
}

/// The same, with the command that gathers them.
pub(crate) fn save_files_from(
    tar: Tar,
    command: &mut Command,
    what: &str,
    server_key: &Path,
    backup: &Path,
) -> Result<(u64, Files), Box<dyn Error>> {
    let some_changed =
        |status: &ExitStatus| tar == Tar::Gnu && status.code() == Some(FILES_CHANGED);
    let is_good = |status: &ExitStatus| status.success() || some_changed(status);
    let (bytes, status) = save_when(is_good, command, what, server_key, backup)?;
    let files = if some_changed(&status) { Files::SomeChanged } else { Files::AsTheyWere };
    Ok((bytes, files))
}

/// Saves what a command prints, the program that writes out your database for example. `what` is told to who opens the backup. Gives its size.
pub fn save_output_of(
    command: &mut Command,
    what: &str,
    server_key: &Path,
    backup: &Path,
) -> Result<u64, Box<dyn Error>> {
    save_when(ExitStatus::success, command, what, server_key, backup).map(|(bytes, _)| bytes)
}

fn save_when(
    is_good: impl Fn(&ExitStatus) -> bool,
    command: &mut Command,
    what: &str,
    server_key: &Path,
    backup: &Path,
) -> Result<(u64, ExitStatus), Box<dyn Error>> {
    let file = NewFile::create_private(backup)?;
    let sealed = SealedWriter::start(&ServerKey::take(server_key)?, what, file)?;

    // A backup holds files that look alike, far from each other: this looks 128 MB back, and the whole processor works.
    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    parameters.set(CompressionParameter::Threads(available_parallelism().ok()))?;
    parameters.set(CompressionParameter::LongDistance(Some(DEFAULT_LONG_DISTANCE_WINDOW_LOG)))?;
    let mut encoder = Encoder::with_parameters(sealed, &parameters);

    let name = command.get_program().display().to_string();
    let mut child =
        command.stdout(Stdio::piped()).spawn().map_err(|error| format!("{name}: {error}"))?;
    let mut printed = child.stdout.take().ok_or("this command prints nothing")?;
    let copied = io::copy(&mut printed, &mut encoder);
    drop(printed); // a command that still prints stops there
    let status = child.wait()?;
    let bytes = copied.map_err(|error| named(backup, &error))?;
    // Half a backup looks like a whole one the day you need it: it never gets its name.
    if !is_good(&status) {
        return Err(format!("{name} failed, and no backup was made: {status}").into());
    }
    if bytes == 0 {
        return Err(format!("{name} printed nothing, and no backup was made").into());
    }
    encoder.finish()?.end()?.keep()?;
    Ok((fs::metadata(backup)?.len(), status))
}

/// Cuts what it is given in pieces, and seals each.
struct SealedWriter {
    sealer: Sealer<Nowhere>,
    piece: Vec<u8>,
    file: NewFile,
}

impl SealedWriter {
    /// The keys of this backup come out of that of the server and of a number drawn at random. The file of the server may be put back as it was,
    /// with a snapshot of the machine: two nights would have the same key, and that opens both.
    fn start(server_key: &Saved, what: &str, mut file: NewFile) -> Result<Self, Box<dyn Error>> {
        let mut salt = [0; BRANCH_SALT_BYTES];
        getrandom::fill(&mut salt)?;
        let line = server_key.branch(&salt, PIECES_PER_KEY).ok_or("no key for this backup")?;
        file.write_all(MARK)?;
        file.write_all(&server_key.next_number().to_be_bytes())?;
        file.write_all(&salt)?;
        let sealer = Sealer::new(line, Nowhere);
        let mut writer = Self { sealer, piece: Vec::with_capacity(1 + PIECE_BYTES), file };
        writer.piece.extend(seconds_now().to_be_bytes());
        writer.piece.extend(what.bytes());
        writer.seal_piece(ABOUT)?;
        Ok(writer)
    }

    fn seal_piece(&mut self, kind: u8) -> io::Result<()> {
        self.piece.insert(0, kind);
        let sealed = self.sealer.seal(&self.piece).map_err(io::Error::other)?;
        self.piece.clear();
        let length = u32::try_from(sealed.len()).map_err(io::Error::other)?;
        self.file.write_all(&length.to_be_bytes())?;
        self.file.write_all(&sealed)
    }

    fn end(mut self) -> io::Result<NewFile> {
        self.seal_piece(LAST)?;
        Ok(self.file)
    }
}

impl Write for SealedWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.piece.len() == PIECE_BYTES {
            self.seal_piece(MORE)?;
        }
        let count = bytes.len().min(PIECE_BYTES - self.piece.len());
        self.piece.extend_from_slice(&bytes[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A backup that is being opened: what was saved, and when.
pub struct Opened {
    pub what: String,
    pub made_at: String,
    pub content: Decoder<'static, SealedReader>,
}

pub fn open(backup: &Path, home_key: &Path) -> Result<Opened, Box<dyn Error>> {
    let mut line = first_line(&read_home_key(home_key)?)?;
    let in_backup = |error: io::Error| named(backup, &error);
    let refused = |why: &str| format!("{}: {why}", backup.display());
    let mut file = BufReader::new(File::open(backup).map_err(in_backup)?);
    let (mut mark, mut number, mut salt) =
        ([0; MARK.len()], [0; NUMBER_BYTES], [0; BRANCH_SALT_BYTES]);
    if file.read_exact(&mut mark).is_err() || mark != *MARK {
        return Err(refused("this is not a backup").into());
    }
    let start = file.read_exact(&mut number).and_then(|()| file.read_exact(&mut salt));
    start.map_err(|_| refused(CUT))?;
    // Another number, or another salt, gives keys that open nothing.
    let of_this_backup = line.move_to(u32::from_be_bytes(number));
    let of_this_backup = of_this_backup.and_then(|()| line.branch(&salt, PIECES_PER_KEY));
    let mut reader = SealedReader {
        archive: Archive::new(of_this_backup.ok_or("no key for this backup")?),
        file,
        last_number: None,
        piece: io::Cursor::default(),
        is_over: false,
    };
    let (ABOUT, about) = reader.open_piece().map_err(in_backup)? else {
        return Err(refused("its beginning is missing").into());
    };
    let (seconds, what) = about.split_first_chunk().ok_or_else(|| refused(CHANGED))?;
    Ok(Opened {
        what: String::from_utf8_lossy(what).into_owned(),
        made_at: date_and_time_of(u64::from_be_bytes(*seconds)),
        content: Decoder::new(reader),
    })
}

/// The two files look alike.
fn read_home_key(path: &Path) -> Result<PairingKey, Box<dyn Error>> {
    if ServerKey::read(path).is_ok() {
        let advice = "this is the key of the server, that only makes backups: take the one that stayed at home";
        return Err(format!("{}: {advice}", path.display()).into());
    }
    read_key(path)
}

/// Opens the pieces one after the other. One that was changed, moved, taken from another backup or left out is an error.
pub struct SealedReader {
    archive: Archive,
    file: BufReader<File>,
    last_number: Option<u32>,
    piece: io::Cursor<Vec<u8>>,
    is_over: bool,
}

impl SealedReader {
    fn open_piece(&mut self) -> io::Result<(u8, Vec<u8>)> {
        let mut length = [0; 4];
        let cut = |_| io::Error::other(CUT);
        self.file.read_exact(&mut length).map_err(cut)?;
        let length = u32::from_be_bytes(length) as usize;
        if length > 1 + PIECE_BYTES + ADDED_BYTES {
            return Err(io::Error::other(CHANGED));
        }
        let mut sealed = vec![0; length];
        self.file.read_exact(&mut sealed).map_err(cut)?;
        let opened = self.archive.open(&sealed);
        let (number, mut content) =
            opened.map_err(|_| io::Error::other("it was changed, or this is not its key"))?;
        if self.last_number.is_some_and(|last| number != last + 1) || content.is_empty() {
            return Err(io::Error::other("a piece of this backup is not in its place"));
        }
        self.last_number = Some(number);
        let kind = content.remove(0);
        Ok((kind, content))
    }
}

impl Read for SealedReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.piece.read(buffer)?;
        if count > 0 || self.is_over || buffer.is_empty() {
            return Ok(count);
        }
        let (kind, piece) = self.open_piece()?;
        self.is_over = kind == LAST;
        // Noise, or the backup of another night, put behind this one.
        if self.is_over && self.file.read(&mut [0; 1])? > 0 {
            return Err(io::Error::other(CHANGED));
        }
        self.piece = io::Cursor::new(piece);
        self.piece.read(buffer)
    }
}

/// `photos-3f9a21b0`: what the names of the backups of this folder start with. The digits come out of the whole path and of the pair of keys: two
/// folders called `data`, on one server or on two, never count the backups of the other as theirs.
pub fn series_of(name: &str, what: &str, server_key: &Path) -> Result<String, Box<dyn Error>> {
    const DIGITS: usize = 8;
    let pair = {
        let _turn = wait_for(&with_ending(server_key, ".lock"))?;
        ServerKey::read(server_key)?.pair
    };
    let digits = hex::encode(&Sha256::digest(&[&pair[..], what.as_bytes()].concat()));
    Ok(format!("{name}-{}", &digits[..DIGITS]))
}

/// `photos-3f9a21b0-0042-2026-12-26-030059.backup`: one more than the last of this series. The number says the order, and not the date: a server whose
/// clock was wrong for some nights would take last night's backup for the oldest.
pub fn name_for_now(series: &str, backups: &Path) -> io::Result<PathBuf> {
    let last = backups_of(series, backups)?.last().map_or(0, |(number, _)| *number);
    let (number, now) = (last.saturating_add(1), date_and_time_of(seconds_now()));
    Ok(backups.join(format!("{series}-{number:04}-{now}.backup")))
}

/// Removes the oldest backups of this series, and gives their names. Call it once `newest` is whole: that one stays, whatever the others are
/// called.
pub fn keep_the_last(count: usize, series: &str, newest: &Path) -> io::Result<Vec<PathBuf>> {
    let mut others = backups_of(series, newest.parent().unwrap_or(Path::new(".")))?;
    others.retain(|(_, path)| path != newest);
    others.truncate((others.len() + 1).saturating_sub(count.max(1)));
    let old: Vec<PathBuf> = others.into_iter().map(|(_, path)| path).collect();
    for path in &old {
        fs::remove_file(path).map_err(|error| named(path, &error))?;
    }
    Ok(old)
}

/// From the first one made to the last, each with its number.
fn backups_of(series: &str, backups: &Path) -> io::Result<Vec<(u64, PathBuf)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(backups).map_err(|error| named(backups, &error))? {
        let path = entry.map_err(|error| named(backups, &error))?.path();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some(number) = number_of_backup(series, &file) {
            found.push((number, path));
        }
    }
    found.sort();
    Ok(found)
}

/// The backups of `photos` are not those of `photos-old`.
fn number_of_backup(series: &str, file: &str) -> Option<u64> {
    const DATE_AND_TIME: &[u8] = b"0000-00-00-000000";
    let rest = file.strip_prefix(series)?.strip_prefix('-')?.strip_suffix(".backup")?;
    let (number, date) = rest.split_once('-')?;
    let is_like = |(byte, model): (u8, &u8)| match model {
        b'0' => byte.is_ascii_digit(),
        separator => byte == *separator,
    };
    let is_date = date.len() == DATE_AND_TIME.len() && date.bytes().zip(DATE_AND_TIME).all(is_like);
    number.parse().ok().filter(|_| is_date)
}
