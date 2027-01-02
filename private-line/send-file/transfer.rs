//! A file from one computer to another: checked at the end, and taken up again where the line was cut.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::VecDeque;
use std::error::Error;
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, TryLockError};
use std::io::{self, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write};
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::Sha256;
use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::held_file;
use crate::on_screen::{changes_the_screen, on_screen};

/// On a slow line, each piece must arrive while the other end is still waiting for it.
const PIECE_BYTES: u64 = 64 * 1024;
const BYTES_WRITTEN_AT_ONCE: usize = 1 << 20;
/// How much may be on its way before the other end says that it came: see `Window`.
const LEAST_BYTES_ON_THE_WAY: u64 = 2 * PIECE_BYTES;
/// Half of what a line keeps for a program that speaks and does not hear: with more, the answers would wait behind it, and both ends for them.
const MOST_BYTES_ON_THE_WAY: u64 = 32 * PIECE_BYTES;
/// What a friend may put on your disk at once.
const LARGEST_FILE_BYTES: u64 = 100 << 30;
/// Reads and writes for the account that runs the program, and nothing for the others.
#[cfg(unix)]
const OWNER_ALONE: u32 = 0o600;
/// Without a word from the other end for so long, the line is dead.
pub const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 60 });
/// Reading the first half of a large file again takes some minutes. Whoever does it says now and then that it goes on.
const TIME_BETWEEN_SIGNS: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 20 });
/// The call before this one may be ending. And when a program starts another one, both hold its files for a moment, those that it lets go meanwhile too.
/// The calls of the tests may be late, on a busy computer.
const TIME_TO_LET_GO: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 1 });
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(10);
/// Nobody has half of a file under its name: they keep what came aside, and the next call goes on from there.
const CHANGED: &str =
    "it changed while it was sent: send it again once nobody writes in it, or send a copy of it";
/// A disk gives a name 255 bytes, and ours is longer until the file is whole.
const LONGEST_NAME_BYTES: usize = 200;

/// Sends a file to somebody who was called. Gives its name over there, once it is whole on their disk.
pub fn send(mut friend: KnownPeer, path: &Path) -> Result<String, Box<dyn Error>> {
    let (mut file, name) = open_to_send(path)?;
    let offered = file.metadata()?;
    let size = offered.len();
    friend.say("file", &[&size.to_le_bytes(), name.as_bytes()].concat())?;

    // They may have the beginning, or all of it, from a call that was cut. If it is the same as ours, only the rest goes.
    friend.set_patience(PATIENCE);
    let (there, their_hash) = read_place(&friend.hear("have")?).ok_or("a strange answer")?;
    let (mut sent, mut hasher) = at_work(&mut friend, || hashed(&mut (&file).take(there)))??;
    if sent != there || hasher.clone().finalize() != their_hash {
        (sent, hasher) = (file.seek(SeekFrom::Start(0))?, Sha256::new());
    }
    friend.say("from", &sent.to_le_bytes())?;

    let mut window = Window::from(sent);
    while sent < size {
        let mut piece = Vec::new();
        (&file).take(PIECE_BYTES.min(size - sent)).read_to_end(&mut piece)?;
        if piece.is_empty() {
            return Err(CHANGED.into());
        }
        hasher.update(&piece);
        friend.say("piece", &piece)?;
        sent += piece.len() as u64;
        window.has_left_at(sent, Instant::now());
        while window.is_full() {
            window.has_arrived(read_number(&friend.hear("arrived")?).ok_or("a strange answer")?);
        }
    }
    while window.arrived < size {
        window.has_arrived(read_number(&friend.hear("arrived")?).ok_or("a strange answer")?);
    }
    if has_changed(&offered, &file.metadata()?) {
        return Err(CHANGED.into()); // without this last word, it has no name on their disk
    }
    friend.say("end", &hasher.finalize())?;
    let name = friend.hear("kept")?;
    // It is whole on their disk: a line that falls during the goodbye takes nothing away.
    friend.hang_up().or_else(|error| if error.is_a_cut() { Ok(()) } else { Err(error) })?;
    Ok(on_screen(name))
}

/// Whether somebody wrote in the file since it was offered: a log grows while it leaves, and only its beginning would arrive.
fn has_changed(offered: &Metadata, now: &Metadata) -> bool {
    let dates = (offered.modified().ok(), now.modified().ok());
    offered.len() != now.len() || dates.0 != dates.1
}

/// Does a long work, and says now and then that it goes on. So a silence is a dead line, and nobody waits in front of one.
pub fn at_work<Outcome: Send>(
    friend: &mut KnownPeer,
    work: impl FnOnce() -> Outcome + Send,
) -> Result<Outcome, CallError> {
    thread::scope(|scope| {
        let (sender, outcome) = channel();
        let worker = scope.spawn(move || sender.send(work()));
        loop {
            match outcome.recv_timeout(TIME_BETWEEN_SIGNS) {
                Ok(outcome) => return Ok(outcome),
                Err(RecvTimeoutError::Timeout) => friend.still_here()?,
                Err(RecvTimeoutError::Disconnected) => match worker.join() {
                    Err(reason) => resume_unwind(reason), // the work has stopped there, and so do we
                    Ok(_) => return Err(CallError::Silence),
                },
            }
        }
    })
}

/// The file, and its name at the other end. Whatever they would refuse is said here, before anybody is called.
pub fn open_to_send(path: &Path) -> Result<(File, &str), Box<dyn Error>> {
    // Asked before it is opened: Windows does not open a folder, and a pipe waits until somebody writes in it.
    let what = fs::metadata(path)?;
    if what.is_dir() {
        return Err("this is not a file: put a folder in an archive first".into());
    }
    if !what.is_file() {
        return Err("this is no file on a disk: write what comes out of it in a file first".into());
    }
    let name = path.file_name().ok_or("this file has no name")?;
    let name = name.to_str().ok_or("the name of this file is not in UTF-8: give it another one")?;
    name_of_a_file(name.as_bytes()).map_err(|error| format!("{error}: give it another one"))?;
    Ok((File::open(path)?, name))
}

/// What is on its way. The system takes a million bytes at once, then nothing for a minute on a slow line, which looks like silence. So
/// this follows the line: more at once while each piece arrives within a second, and half as much when one takes longer.
pub struct Window {
    pub bytes: u64,
    arrived: u64,
    /// Where each piece ends in the file, and when it left.
    on_the_way: VecDeque<(u64, Instant)>,
}

impl Window {
    pub fn from(arrived: u64) -> Self {
        Self { bytes: LEAST_BYTES_ON_THE_WAY, arrived, on_the_way: VecDeque::new() }
    }

    pub fn has_left_at(&mut self, end: u64, left_at: Instant) {
        self.on_the_way.push_back((end, left_at));
    }

    fn is_full(&self) -> bool {
        self.on_the_way.back().is_some_and(|(end, _)| end - self.arrived > self.bytes)
    }

    pub fn has_arrived(&mut self, arrived: u64) {
        while self.on_the_way.front().is_some_and(|(end, _)| *end <= arrived) {
            let Some((end, left_at)) = self.on_the_way.pop_front() else { break };
            self.arrived = end;
            self.bytes = if left_at.elapsed() < Duration::from_secs(1) {
                (self.bytes + PIECE_BYTES).min(MOST_BYTES_ON_THE_WAY)
            } else {
                (self.bytes / 2).max(LEAST_BYTES_ON_THE_WAY)
            };
        }
    }
}

/// A file that is whole on our disk.
#[derive(Debug, PartialEq, Eq)]
pub enum Received {
    Now(PathBuf),
    /// By an earlier call, that was cut before they knew it: they send it again.
    Before(PathBuf),
}

/// Takes one file from somebody who was let in. Each person has a folder of their own in `inbox`.
pub fn receive(friend: &mut KnownPeer, inbox: &Path) -> Result<Received, Box<dyn Error>> {
    friend.set_patience(PATIENCE);
    let received = receive_or_say_why(friend, inbox);
    match &received {
        // The call is still good: they learn that the name is taken, or the disk full.
        Err(error) if !error.is::<CallError>() => friend.decline(&error.to_string())?,
        _ => {}
    }
    received
}

fn receive_or_say_why(friend: &mut KnownPeer, inbox: &Path) -> Result<Received, Box<dyn Error>> {
    let offer = friend.hear("file")?;
    let (size, name) = offer.split_first_chunk::<8>().ok_or("this is not an offer")?;
    let (size, name) = (u64::from_le_bytes(*size), name_of_a_file(name)?);
    if size > LARGEST_FILE_BYTES {
        return Err(format!("{size} bytes are too many: {LARGEST_FILE_BYTES} at most").into());
    }

    let folder = inbox.join(&friend.person().name);
    make_folder_for_us(&folder)?;
    let path = folder.join(name);
    let unfinished = folder.join(format!("{name}.unfinished"));
    let mut file = open_for_us_alone(&unfinished, name)?;
    if fs::exists(&path)? {
        fs::remove_file(&unfinished)?; // nobody would ever finish it
        show_what_is_there(friend, &path, name, size)?;
        return Ok(Received::Before(path));
    }

    // Without the name, "no space left" says little to whoever reads a journal.
    let about_it = |error: io::Error| {
        if is_a_full_disk(&error) {
            // This half would keep the disk full, and nothing would come in any more.
            fs::remove_file(&unfinished).ok();
        }
        format!("{name}: {error}")
    };
    let (there, mut hasher) = at_work(friend, || hashed(&mut file))?.map_err(about_it)?;
    friend.say("have", &[&there.to_le_bytes()[..], &hasher.clone().finalize()].concat())?;
    let mut arrived = read_number(&friend.hear("from")?).ok_or("a strange answer")?;
    if arrived != there {
        (arrived, hasher) = (0, Sha256::new());
        file.set_len(0).map_err(about_it)?;
        file.seek(SeekFrom::Start(0)).map_err(about_it)?;
    }
    // A disk takes a large piece as fast as a small one. What is in there when the call is cut is written too.
    let mut file = BufWriter::with_capacity(BYTES_WRITTEN_AT_ONCE, file);
    while arrived < size {
        let piece = friend.hear("piece")?;
        arrived += piece.len() as u64;
        if piece.is_empty() || arrived > size {
            return Err("this is not the file that was offered".into());
        }
        file.write_all(&piece).map_err(about_it)?;
        hasher.update(&piece);
        friend.say("arrived", &arrived.to_le_bytes())?;
    }
    let file = file.into_inner().map_err(|error| about_it(error.into_error()))?;
    if friend.hear("end")? != hasher.finalize() {
        fs::remove_file(&unfinished)?;
        return Err("what came is not the file: send it again".into());
    }
    at_work(friend, || file.sync_all())?.map_err(about_it)?;
    let path = give_name(&unfinished, &path).map_err(about_it)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    friend.say("kept", name.as_bytes())?;
    Ok(Received::Now(path))
}

/// They may send again a file that came whole, when the line fell before they heard it. If it is the same, they hear it now. Another file of this name
/// stays as it is.
fn show_what_is_there(
    friend: &mut KnownPeer,
    path: &Path,
    name: &str,
    size: u64,
) -> Result<(), Box<dyn Error>> {
    let another = || format!("{name} is there already, and it is another file");
    let there = fs::metadata(path)?;
    if !there.is_file() || there.len() != size {
        return Err(another().into());
    }
    let mut file = File::open(path)?;
    let (there, hasher) = at_work(friend, || hashed(&mut file))??;
    let hash = hasher.finalize();
    friend.say("have", &[&there.to_le_bytes()[..], &hash].concat())?;
    let from = read_number(&friend.hear("from")?).ok_or("a strange answer")?;
    if from != size || friend.hear("end")? != hash {
        return Err(another().into());
    }
    Ok(friend.say("kept", name.as_bytes())?)
}

fn is_a_full_disk(error: &io::Error) -> bool {
    let kinds = [ErrorKind::StorageFull, ErrorKind::QuotaExceeded, ErrorKind::FileTooLarge];
    kinds.contains(&error.kind())
}

/// A name comes from the other end: `../` in it would leave the folder.
fn name_of_a_file(name: &[u8]) -> Result<&str, Box<dyn Error>> {
    let name = std::str::from_utf8(name)?;
    match fault_of(name) {
        Some(fault) => Err(format!("{name:?} is not a name for a file: {fault}").into()),
        None => Ok(name),
    }
}

fn fault_of(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("it is empty");
    }
    if name.starts_with('.') {
        return Some("it starts with a point, and would be hidden");
    }
    if name.ends_with(".unfinished") {
        return Some("a file that is on its way ends so");
    }
    if name.contains(['/', '\\', ':']) {
        return Some("/, \\ and : lead to another place");
    }
    if name.contains(changes_the_screen) {
        return Some("it ends the line, or turns its letters around");
    }
    (name.len() > LONGEST_NAME_BYTES).then_some("it is longer than 200 bytes")
}

/// The other accounts of this computer do not look inside. A folder that is there already keeps its rights.
fn make_folder_for_us(folder: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(folder)
}

/// Opens what an earlier call left, or a new file, that nobody else can read. Two calls that send the same name at once do not write in
/// the same one.
pub fn open_for_us_alone(unfinished: &Path, name: &str) -> Result<File, Box<dyn Error>> {
    let started = Instant::now();
    loop {
        let file = match open_or_make(unfinished) {
            Err(error) if may_be_going(&error) && started.elapsed() < TIME_TO_LET_GO => {
                thread::sleep(TIME_BETWEEN_TRIES);
                continue;
            }
            opened => opened?,
        };
        match file.try_lock() {
            // The call that had it has ended since we opened it, and this file has its own name now.
            Ok(()) if !is_at(unfinished, &file)? => {}
            // Somebody gave this name to another file, and we would write over that one: the name goes away. Only now that the file is ours: the call that had
            // it gives it its own name before it takes this one away, and would not find it any more.
            Ok(()) if has_a_second_name(unfinished) => held_file::remove(unfinished)?,
            Ok(()) => {
                // That of an earlier call may have been opened to others since. The disk of a USB key knows nothing of rights, and refuses.
                #[cfg(unix)]
                file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(OWNER_ALONE))
                    .ok();
                return Ok(file);
            }
            Err(TryLockError::WouldBlock) if started.elapsed() < TIME_TO_LET_GO => {
                thread::sleep(TIME_BETWEEN_TRIES);
            }
            Err(TryLockError::WouldBlock) => {
                let words = "another call is still sending";
                return Err(format!("{words} {name}: try again in a minute").into());
            }
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
}

fn open_or_make(unfinished: &Path) -> io::Result<File> {
    // A link that somebody put there leads to another file, and we would write over that one: it goes away.
    if unfinished.is_symlink() {
        fs::remove_file(unfinished)?;
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, OWNER_ALONE);
    match options.open(unfinished) {
        // No call of ours made a file that is closed to us.
        Err(error) if is_closed_to_us(&error) && has_a_second_name(unfinished) => {
            fs::remove_file(unfinished)?;
            options.open(unfinished)
        }
        opened => opened,
    }
}

fn is_at(path: &Path, file: &File) -> io::Result<bool> {
    match File::open(path) {
        Ok(there) => Ok(place_of(&there)? == place_of(file)?),
        Err(error) if error.kind() == ErrorKind::NotFound || may_be_going(&error) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Windows says the same of a file that another call removes: see `may_be_going`.
fn is_closed_to_us(error: &io::Error) -> bool {
    !cfg!(windows) && error.kind() == ErrorKind::PermissionDenied
}

/// Of a file that another call removes at this very moment, Windows says "access denied", as of one that is not ours.
fn may_be_going(error: &io::Error) -> bool {
    cfg!(windows) && error.kind() == ErrorKind::PermissionDenied
}

/// The disk of a file, and its number there.
#[cfg(unix)]
fn place_of(file: &File) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    Ok((metadata.dev(), metadata.ino()))
}

#[cfg(windows)]
fn place_of(file: &File) -> io::Result<(u64, u64)> {
    let seen = winapi_util::file::information(file)?;
    Ok((seen.volume_serial_number(), seen.file_index()))
}

/// Whether this is a second name of a file that has one elsewhere. That of a file on its way has none, but for the instant when its call gives it its own.
fn has_a_second_name(path: &Path) -> bool {
    #[cfg(unix)]
    let names = fs::metadata(path).map(|there| std::os::unix::fs::MetadataExt::nlink(&there));
    #[cfg(windows)]
    let names = File::open(path)
        .and_then(winapi_util::file::information)
        .map(|there| there.number_of_links());
    names.is_ok_and(|names| names > 1)
}

/// Gives the whole file its name. If somebody took that name meanwhile, theirs stays, and ours is the next one: `plan-2.txt`.
fn give_name(unfinished: &Path, wanted: &Path) -> io::Result<PathBuf> {
    let (stem, ending) = (wanted.file_stem().unwrap_or_default(), wanted.extension());
    let mut path = wanted.to_owned();
    for number in 2_u32.. {
        // Unlike `rename`, this never writes over a file.
        match fs::hard_link(unfinished, &path) {
            Ok(()) => return held_file::remove(unfinished).map(|()| path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(_) => {
                // A USB key has no such links. An empty file holds the name for us until ours takes its place.
                match File::create_new(&path) {
                    Ok(_) => return held_file::rename(unfinished, &path).map(|()| path),
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
            }
        }
        let mut name = stem.to_owned();
        name.push(format!("-{number}"));
        if let Some(ending) = ending {
            name.push(".");
            name.push(ending);
        }
        path.set_file_name(name);
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Reads to the end, and gives the count of bytes.
fn hashed(from: &mut impl Read) -> io::Result<(u64, Sha256)> {
    let mut piece = vec![0; 1 << 20];
    let (mut read, mut hasher) = (0, Sha256::new());
    loop {
        let count = from.read(&mut piece)?;
        if count == 0 {
            return Ok((read, hasher));
        }
        hasher.update(&piece[..count]);
        read += count as u64;
    }
}

fn read_number(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

/// How much of the file is there, and the SHA-256 of it.
fn read_place(bytes: &[u8]) -> Option<(u64, [u8; 32])> {
    let (count, hash) = bytes.split_first_chunk::<8>()?;
    Some((u64::from_le_bytes(*count), hash.try_into().ok()?))
}
