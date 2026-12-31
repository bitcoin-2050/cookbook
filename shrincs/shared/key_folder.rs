//! A key in a folder, with the state that says which of its short signatures are used.
//!
//! Each short signature uses up a number of the key, and a number that signs two messages lets anyone forge your signature. So the
//! state never goes back, and is never made again. If it is lost or damaged, if the folder was copied, or came back from a backup, the key
//! signs without one from then on, in 5,777 bytes, unless you ask for less. Whoever verifies sees no difference.
//!
//! A backup that comes back brings its old state with it, and nothing in the folder can tell. So this machine remembers apart, in the folder
//! of the account, how far each key went. The backup of the whole account brings that back too. But what a backup puts back is another file, and both the folder
//! and the account say which file the state was, by its number on the disk.
//!
//! One thing is not seen: a disk that goes back as a whole, by an image or a snapshot. Then remove the file `state` before you sign.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt;
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::params::{
    FXMSS_HEIGHT, HASH_SIZE_BYTES, INDICATOR_SIZE_BYTES, RANDOMIZER_SIZE_BYTES,
    WOTS_C_SIGNATURE_SIZE_BYTES, leaf_index_size_bytes,
};
use bitcoin2050_shrincs::{
    FxmssStructure, SecretKey, Signer, StateRecord, StateReservation, generate_keys, wipe,
};

use crate::files::{
    Readers, create_again, named, open_lock, replace, sync_folder_of, with_ending, write_new,
    write_new_folder,
};
use crate::keys::{SIGNATURE_BYTES, read_signer, write_public_key, write_secret_key};

use crate::held_file;

pub const SECRET_KEY: &str = "key.secret";
pub const PUBLIC_KEY: &str = "key.public";
pub const STATE: &str = "state";
/// Which file the state is on this disk, and the next number: a copy of the folder, or a state put back, is another file.
pub const WITNESS: &str = "witness";
/// This file, beside the key, says that the state was lost: no state is read again.
pub const STATE_IS_LOST: &str = "state.lost";

/// The next state, until it takes the place of the last one.
const NEXT: &str = ".next";
const SEED_BYTES: usize = 48;
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(20);

pub struct KeyFolder {
    path: PathBuf,
    /// The key and its tree: the tree is made once, when the folder opens, and not for each signature.
    signer: Signer,
    /// How far this key went on this machine.
    count: PathBuf,
    /// One signer at a time. The system releases it when the program ends, even by a crash.
    _lock: File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Made with the state, and how many more this key can make.
    Short { left: u64 },
    /// Made without it, in 5,777 bytes.
    Long(NoState),
}

/// Why a signature was made without the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoState {
    AllUsed,
    LostOrDamaged,
    /// Another file is in the place of the state: this folder is a copy, or came back from a backup.
    Copied,
    /// The state says fewer signatures than were made.
    WentBack,
    /// This account of this machine never signed with this key. The one that did goes on with the state.
    FromElsewhere,
    /// One of these reasons, seen at an earlier signature.
    SinceBefore,
    /// The state is good, and the next signature is longer than what was asked.
    NextIsLonger {
        bytes: usize,
    },
}

impl fmt::Display for NoState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let why = match self {
            Self::AllUsed => "all the short ones are used",
            Self::LostOrDamaged => "the state is lost or damaged",
            Self::Copied => "this folder is a copy, or was put back from a backup",
            Self::WentBack => "an old state was put back",
            Self::FromElsewhere => "this account does not know how far this key went",
            Self::SinceBefore => "this key has no state any more",
            Self::NextIsLonger { bytes } => return write!(formatter, "the next one has {bytes}"),
        };
        formatter.write_str(why)
    }
}

/// Where this account remembers how far its keys went: apart from the keys, so that their backup does not bring an old count back.
pub fn counts_of_this_account() -> Result<PathBuf, String> {
    let folder_in = |variable: &str| std::env::var_os(variable).map(PathBuf::from);
    let of_the_system = if cfg!(windows) {
        // Out of the folder of the account, that a backup puts back as a whole.
        let places = folder_in("PROGRAMDATA").zip(folder_in("LOCALAPPDATA"));
        let places = places.filter(|(all, own)| all.is_absolute() && own.is_absolute());
        let apart = places.zip(std::env::var("USERNAME").ok()).map(|((all, own), name)| {
            held_file::folder_apart(&all, &own.join("folder-apart"), &name)
                .map_err(|error| format!("{}: {error}", all.display()))
        });
        apart.transpose()?
    } else {
        folder_in("XDG_STATE_HOME")
    };
    counts_in(of_the_system, std::env::home_dir())
}

/// A folder of the system that is empty, or that starts from where we are, counts for nothing, as its standard says: the counts would be beside
/// the key, and come back with it.
pub fn counts_in(of_the_system: Option<PathBuf>, home: Option<PathBuf>) -> Result<PathBuf, String> {
    let folder = of_the_system
        .filter(|folder| folder.is_absolute())
        .or_else(|| home.map(|home| home.join(".local/state")).filter(|home| home.is_absolute()));
    let folder = folder.ok_or("this account has no folder of its own to keep the counts in")?;
    Ok(folder.join("signing-counts"))
}

/// A service often runs under an account without a folder of its own, or on a disk that it may only read.
fn make_the_folder_of_the_counts(counts: &Path) -> Result<(), String> {
    fs::create_dir_all(counts).map_err(|error| {
        let advice = if cfg!(windows) {
            ""
        } else {
            ". This account keeps its counts there: for a service, give another folder in XDG_STATE_HOME"
        };
        named(counts, &format!("{error}{advice}"))
    })
}

impl KeyFolder {
    /// The key and its state are made together, once, in a folder that did not exist. `counts` is where this account remembers how far its
    /// keys went, `counts_of_this_account` unless you have a better place.
    pub fn create(
        path: &Path,
        counts: &Path,
        structure: FxmssStructure,
    ) -> Result<(), Box<dyn Error>> {
        make_the_folder_of_the_counts(counts)?;
        // The folder has its name once everything is in it. What a power cut leaves has none, and goes away: nobody has its public key.
        write_new_folder(path, |folder| make_in(folder, counts, structure))
    }

    /// Waits for another signer to finish, `patience` at most. `structure` is the one that the key was made with. A program that signs often opens it
    /// once, and keeps it: this is where the work is.
    pub fn open(
        path: &Path,
        counts: &Path,
        structure: FxmssStructure,
        patience: Duration,
    ) -> Result<Self, Box<dyn Error>> {
        let signer = read_signer(&path.join(SECRET_KEY), structure)?;
        make_the_folder_of_the_counts(counts)?;
        let count = count_of(signer.secret_key(), counts);
        // One lock for a key, wherever its copies are.
        let lock = take_lock(&count.with_extension("lock"), patience)?;
        Ok(Self { path: path.to_owned(), signer, count, _lock: lock })
    }

    /// A short signature, or a long one when there is no state to trust or no number left.
    pub fn sign(
        &mut self,
        message: &[u8],
        context: &[u8],
    ) -> Result<(Vec<u8>, Kind), Box<dyn Error>> {
        self.sign_within(SIGNATURE_BYTES, message, context)
    }

    /// The same, in `most_bytes` or nothing: a square code has room for 2,953. When it is not possible, no number is used up.
    pub fn sign_within(
        &mut self,
        most_bytes: usize,
        message: &[u8],
        context: &[u8],
    ) -> Result<(Vec<u8>, Kind), Box<dyn Error>> {
        let too_long = |why| format!("no signature of {most_bytes} bytes at most: {why}");
        let (signature, kind) = match self.next_number(most_bytes)? {
            Ok(number) => {
                let budget = self.signer.secret_key().structure().signature_budget();
                let left = budget.saturating_sub(number.counter() + 1);
                let signature = self.signer.sign_stateful(message, context, number)?;
                (signature, Kind::Short { left })
            }
            Err(why) if most_bytes < SIGNATURE_BYTES => return Err(too_long(why).into()),
            Err(why) => (self.signer.sign_stateless(message, context, None)?, Kind::Long(why)),
        };
        Ok((signature.as_bytes().to_vec(), kind))
    }

    /// The next number of the key, already used up on the disk, or why there is none.
    fn next_number(
        &self,
        most_bytes: usize,
    ) -> Result<Result<StateReservation, NoState>, Box<dyn Error>> {
        let lost = self.path.join(STATE_IS_LOST);
        if lost.try_exists().map_err(|error| named(&lost, &error))? {
            return Ok(Err(NoState::SinceBefore));
        }
        let kept = Kept {
            state: read_if_there(&self.path.join(STATE))?,
            witness: read_if_there(&self.path.join(WITNESS))?,
            count: read_if_there(&self.count)?,
        };
        let (number, state) = match self.trusted_state(kept, most_bytes) {
            Ok(next) => next,
            // The state is good, for the account that made the key or for a longer signature.
            Err(why @ (NoState::FromElsewhere | NoState::NextIsLonger { .. })) => {
                return Ok(Err(why));
            }
            Err(why) => {
                // Written before anything is signed: a state put back one day must not be read.
                write_new(&lost, Readers::Everybody, |_| Ok(()))?;
                return Ok(Err(why));
            }
        };
        self.write_state(&state, number.counter())?;
        Ok(Ok(number))
    }

    /// All is on the disk before the signature exists: a power cut costs a number, never the key.
    fn write_state(&self, state: &StateRecord, used: u64) -> Result<(), Box<dyn Error>> {
        let path = self.path.join(STATE);
        let next = with_ending(&path, NEXT);
        write_in_new_file(&next, state)?;
        // Both, since the power may go before the next one takes its place, or just after.
        let either = [StateFile::at(&path, used)?, StateFile::at(&next, used + 1)?];
        write_witness(&self.path, &either)?;
        held_file::rename(&next, &path).map_err(|error| named(&path, &error))?;
        sync_folder_of(&path).map_err(|error| named(&path, &error))?;
        let last = StateFile::at(&path, used + 1)?;
        if last != either[1] {
            // Where the moment is that of the last change, the new name is one.
            write_witness(&self.path, std::slice::from_ref(&last))?;
        }
        // At the end, this one alone: from here on, the state of before is an old one.
        write_count(&self.count, &last)
    }

    /// The next number, and the state once it is used. The state must be whole, the very file that we wrote, and not older than the last signature.
    fn trusted_state(
        &self,
        kept: Kept,
        most_bytes: usize,
    ) -> Result<(StateReservation, StateRecord), NoState> {
        let bytes = kept.state.try_into().map_err(|_| NoState::LostOrDamaged)?;
        let mut state = StateRecord::from_bytes(bytes);
        let next =
            state.next_counter(self.signer.secret_key()).map_err(|_| NoState::LostOrDamaged)?;

        let seen = read_witness(&kept.witness).ok_or(NoState::LostOrDamaged)?;
        let last_here = StateFile::from_line(&kept.count);
        let place = place_on_disk(&self.path.join(STATE)).ok_or(NoState::Copied)?;
        let mut ours = seen.iter().chain(&last_here).filter(|file| file.place == place).peekable();
        ours.peek().ok_or(NoState::Copied)?;
        let signed_here = last_here.as_ref().ok_or(NoState::FromElsewhere)?.next;
        if next < signed_here || !ours.any(|file| file.next <= next) {
            return Err(NoState::WentBack);
        }
        let structure = self.signer.secret_key().structure();
        let bytes = bytes_of_short(structure, next).ok_or(NoState::AllUsed)?;
        if bytes > most_bytes {
            return Err(NoState::NextIsLonger { bytes });
        }
        let number = state.reserve(self.signer.secret_key()).map_err(|_| NoState::AllUsed)?;
        Ok((number, state))
    }
}

/// What the disk holds of a state, before anything of it is trusted.
struct Kept {
    state: Vec<u8>,
    witness: Vec<u8>,
    count: Vec<u8>,
}

/// Nothing when it is not there. One that cannot be read is not lost: `sudo` may have left it to another account, and the error says so.
fn read_if_there(path: &Path) -> Result<Vec<u8>, String> {
    match fs::read(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        read => read.map_err(|error| named(path, &error)),
    }
}

/// Makes a key, its state and what goes with them in this folder.
fn make_in(folder: &Path, counts: &Path, structure: FxmssStructure) -> Result<(), Box<dyn Error>> {
    let mut seed = [0; SEED_BYTES];
    getrandom::fill(&mut seed)?;
    let secret_key = generate_keys(&seed, structure);
    wipe(&mut seed);

    write_secret_key(&folder.join(SECRET_KEY), &secret_key)?;
    write_in_new_file(&folder.join(STATE), &StateRecord::new(&secret_key)?)?;
    let state = StateFile::at(&folder.join(STATE), 0)?;
    write_witness(folder, std::slice::from_ref(&state))?;
    write_count(&count_of(&secret_key, counts), &state)?;
    write_public_key(&folder.join(PUBLIC_KEY), &secret_key)?;
    Ok(())
}

/// Under this name from the start, unlike what `write_new` makes: when a file had two names, Windows may refuse that the next one takes its place, for as
/// long as an antivirus looks at it.
fn write_in_new_file(path: &Path, state: &StateRecord) -> Result<(), String> {
    let written = create_again(path, Readers::OwnerOnly).and_then(|mut file| {
        file.write_all(&state.to_bytes())?;
        file.sync_all()
    });
    written.map_err(|error| named(path, &error))
}

/// The size of the signature that this number makes: the deeper its place in the tree of the key, the longer. `None` once all are used.
pub fn bytes_of_short(structure: FxmssStructure, number: u64) -> Option<usize> {
    let depth = FXMSS_HEIGHT - structure.leaf_for_counter(number)?.height();
    let start = INDICATOR_SIZE_BYTES + RANDOMIZER_SIZE_BYTES + leaf_index_size_bytes(depth);
    Some(start + WOTS_C_SIGNATURE_SIZE_BYTES + usize::from(depth) * HASH_SIZE_BYTES)
}

/// The file that says how far this key went, named after it.
fn count_of(secret_key: &SecretKey, counts: &Path) -> PathBuf {
    let name = Sha256::digest(&secret_key.public_key().to_bytes());
    counts.join(hex::encode(&name[..16]))
}

/// A state that we wrote: which file it is, and the next number that it holds.
#[derive(Debug, PartialEq, Eq)]
struct StateFile {
    place: String,
    next: u64,
}

impl StateFile {
    fn at(path: &Path, next: u64) -> Result<Self, String> {
        let nameless = "this disk does not say which file it is, or it has a second name";
        let place = place_on_disk(path).ok_or_else(|| named(path, &nameless))?;
        Ok(Self { place, next })
    }

    fn to_line(&self) -> String {
        format!("{} {}", self.place, self.next)
    }

    fn from_line(line: &[u8]) -> Option<Self> {
        let (place, next) = str::from_utf8(line).ok()?.split_once(' ')?;
        Some(Self { place: place.to_owned(), next: next.parse().ok()? })
    }
}

fn write_count(path: &Path, last: &StateFile) -> Result<(), Box<dyn Error>> {
    replace(path, Readers::OwnerOnly, last.to_line().as_bytes())
        .map_err(|error| named(path, &error).into())
}

/// The files that the state may be, one a line, then their SHA-256.
fn write_witness(folder: &Path, files: &[StateFile]) -> Result<(), Box<dyn Error>> {
    let lines: String = files.iter().map(|file| file.to_line() + "\n").collect();
    let sum = hex::encode(&Sha256::digest(lines.as_bytes()));
    let path = folder.join(WITNESS);
    replace(&path, Readers::OwnerOnly, (lines + &sum).as_bytes())
        .map_err(|error| named(&path, &error).into())
}

fn read_witness(witness: &[u8]) -> Option<Vec<StateFile>> {
    let end_of_lines = witness.iter().rposition(|byte| *byte == b'\n')? + 1;
    let (lines, sum) = witness.split_at(end_of_lines);
    let is_whole = hex::encode(&Sha256::digest(lines)).as_bytes() == sum;
    let lines = lines.split(|byte| *byte == b'\n').filter(|line| !line.is_empty());
    if is_whole { lines.map(StateFile::from_line).collect() } else { None }
}

/// What no copy of a file has: its number on the disk, with the moment when it was made, since a disk gives the number of a file that is gone to another
/// one. Nothing for a file that has two names, by `ln` or `cp -l`: both folders would go on from it.
#[cfg(unix)]
fn place_on_disk(file: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::metadata(file).ok()?;
    let made = metadata.created().ok().and_then(nanoseconds);
    // Some systems do not say it. When the file last changed is as good, and `chmod` costs the short signatures there.
    let made = made.unwrap_or_else(|| {
        i128::from(metadata.ctime()) * 1_000_000_000 + i128::from(metadata.ctime_nsec())
    });
    (metadata.nlink() == 1).then(|| format!("{}-{made}", metadata.ino()))
}

/// The same on Windows, whose disks give the number of a file that is gone to no other one. The moment when a file was made says nothing there:
/// `robocopy` gives it to a copy, and on a disk that has short names, a file takes that of the one that had its name some seconds before.
#[cfg(windows)]
fn place_on_disk(file: &Path) -> Option<String> {
    const UNKNOWN: [u64; 2] = [0, u64::MAX];
    let seen = winapi_util::file::information(&File::open(file).ok()?).ok()?;
    let number = seen.file_index();
    let is_one_file = !UNKNOWN.contains(&number) && seen.number_of_links() == 1;
    is_one_file.then(|| format!("{}-{number}", seen.volume_serial_number()))
}

#[cfg(unix)]
fn nanoseconds(time: std::time::SystemTime) -> Option<i128> {
    let since_1970 = time.duration_since(std::time::UNIX_EPOCH).ok()?;
    i128::try_from(since_1970.as_nanos()).ok()
}

/// It asks again until `patience` is over: a program that is starting, and has a copy of our files for an instant, makes nobody fail.
fn take_lock(path: &Path, patience: Duration) -> Result<File, Box<dyn Error>> {
    let lock = open_lock(path).map_err(|error| named(path, &error))?;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::Error(error)) => return Err(named(path, &error).into()),
            Err(TryLockError::WouldBlock) if start.elapsed() >= patience => {
                return Err("another signer uses this key".into());
            }
            Err(TryLockError::WouldBlock) => thread::sleep(TIME_BETWEEN_TRIES),
        }
    }
}
