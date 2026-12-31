//! At the quay: the port asks any computer of the ship for the watches that it does not have, and goes on where the line was cut.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeSet;
use std::fmt::{self, Display};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::files::{named, open_lock, open_ours, with_ending};
use crate::ship::{MOST_PAGE_BYTES, good_watch};
use crate::signed_pages::{Seal, each_page, last_number, page_file, read_page};
use crate::turn::take_turn;

use crate::held_file;

/// Both ends say it: another program with the same keys is not this one.
pub const PURPOSE: &str = "voyages of my-company v1";
const PIECE_BYTES: usize = 256 << 10;
/// The end of the name of a watch that is not whole yet.
const PART: &str = ".part";

/// The watches of a folder.
fn watches_in(folder: &Path) -> Result<BTreeSet<u64>, String> {
    let is_there = |watch: &u64| page_file(folder, *watch).exists();
    Ok((1..=last_number(folder)?).filter(is_there).collect())
}

/// Aboard: answers everything that the port asks in a call, and gives how many bytes left.
pub fn answer_the_port(folder: &Path, port: &mut KnownPeer) -> Result<u64, CallError> {
    let mut given = 0;
    loop {
        let (word, bytes) = match port.hear_any() {
            Err(CallError::HungUp) => return Ok(given),
            heard => heard?,
        };
        let said = String::from_utf8_lossy(&bytes).into_owned();
        match word.as_str() {
            "which" => match watches_in(folder) {
                Ok(watches) => {
                    let numbers: Vec<String> = watches.iter().map(u64::to_string).collect();
                    port.say("watches", numbers.join(" ").as_bytes())?;
                }
                Err(why) => port.decline(&why)?,
            },
            "give" => match piece_of(folder, &said) {
                Ok(piece) => {
                    given += piece.len() as u64;
                    port.say("piece", &piece)?;
                }
                Err(why) => port.decline(&why)?,
            },
            _ => port.decline("which watches, or a piece of one")?,
        }
    }
}

/// `7 262144`: watch 7, from this byte on. An empty piece says that nothing is left.
fn piece_of(folder: &Path, asked: &str) -> Result<Vec<u8>, String> {
    let numbers = asked
        .split_once(' ')
        .and_then(|(watch, start)| Some((watch.parse::<u64>().ok()?, start.parse::<u64>().ok()?)));
    let (watch, start) = numbers.ok_or("a watch, and where to begin")?;
    let path = page_file(folder, watch);
    let read = || {
        let mut file = File::open(&path)?;
        file.seek(SeekFrom::Start(start))?;
        let mut piece = Vec::new();
        file.take(PIECE_BYTES as u64).read_to_end(&mut piece).map(|_| piece)
    };
    read().map_err(|error| format!("watch {watch}: {error}"))
}

/// What the calls brought.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub watches: Vec<u64>,
    pub bytes: u64,
    /// The watches that a computer gave otherwise than the ship signed them.
    pub refused: Vec<String>,
}

/// Why a call ended before everything was here.
#[derive(Debug)]
pub enum NotTaken {
    /// Call again, the same computer or another one.
    Line(CallError),
    /// Our own disk.
    Here(String),
    /// This copy is not what the ship signed.
    BadCopy(String),
}

impl From<CallError> for NotTaken {
    fn from(error: CallError) -> Self {
        Self::Line(error)
    }
}

impl Display for NotTaken {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line(error) => write!(text, "{error}"),
            Self::Here(why) | Self::BadCopy(why) => text.write_str(why),
        }
    }
}

/// The folder of a voyage at the port. One program at a time fills it.
pub struct Voyage {
    folder: PathBuf,
    ship: String,
    public_key: Vec<u8>,
    _alone: File,
}

impl Voyage {
    /// The first time makes the folder.
    pub fn open(folder: &Path, ship: &str, public_key: &[u8]) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        Self::open_existing(folder, ship, public_key)
    }

    /// The voyage must be there: with a wrong letter in its name, "0 watches as the ship signed them" would be true.
    pub fn open_existing(folder: &Path, ship: &str, public_key: &[u8]) -> Result<Self, String> {
        let alone = open_lock(&folder.join("lock")).map_err(|error| named(folder, &error))?;
        if !take_turn(&alone).map_err(|error| named(folder, &error))? {
            return Err(named(folder, &"another program fills this voyage"));
        }
        let (folder, ship, public_key) = (folder.to_owned(), ship.to_owned(), public_key.to_vec());
        Ok(Self { folder, ship, public_key, _alone: alone })
    }

    /// Takes every watch that is not here yet from one computer. Cut in the middle, call again, this one or another: what came is kept.
    pub fn take_from(&self, computer: &mut KnownPeer, taken: &mut Taken) -> Result<(), NotTaken> {
        computer.say("which", b"")?;
        let there = numbers_in(&computer.hear("watches")?)?;
        let here = watches_in(&self.folder).map_err(NotTaken::Here)?;
        for watch in there.difference(&here).copied() {
            let was_begun = self.part_of(watch).exists();
            let mut outcome = self.take_watch(computer, watch, taken);
            // The beginning may come from a copy that was damaged, of another computer: once more, from the first byte.
            if was_begun && matches!(outcome, Err(NotTaken::BadCopy(_))) {
                outcome = self.take_watch(computer, watch, taken);
            }
            match outcome {
                Ok(()) => taken.watches.push(watch),
                Err(NotTaken::BadCopy(why)) => taken.refused.push(format!("watch {watch}: {why}")),
                Err(why) => return Err(why),
            }
        }
        Ok(())
    }

    fn part_of(&self, watch: u64) -> PathBuf {
        with_ending(&page_file(&self.folder, watch), PART)
    }

    /// One watch, from where it was left. It gets its name once it is whole and the ship signed it.
    fn take_watch(
        &self,
        computer: &mut KnownPeer,
        watch: u64,
        taken: &mut Taken,
    ) -> Result<(), NotTaken> {
        let part = self.part_of(watch);
        let failed = |error: io::Error| NotTaken::Here(named(&part, &error));
        let mut options = OpenOptions::new();
        let mut file = open_ours(&part, options.write(true).create(true)).map_err(failed)?;
        let mut length = file.seek(SeekFrom::End(0)).map_err(failed)?;
        while length <= MOST_PAGE_BYTES as u64 {
            computer.say("give", format!("{watch} {length}").as_bytes())?;
            let piece = computer.hear("piece")?;
            if piece.is_empty() {
                break;
            }
            file.write_all(&piece).map_err(failed)?;
            length += piece.len() as u64;
            taken.bytes += piece.len() as u64;
        }
        file.sync_all().map_err(failed)?;
        drop(file);
        let bytes = fs::read(&part).map_err(failed)?;
        if let Err(why) = good_watch(&bytes, watch, &self.ship, &self.public_key) {
            fs::remove_file(&part).map_err(failed)?;
            return Err(NotTaken::BadCopy(why));
        }
        held_file::rename(&part, page_file(&self.folder, watch)).map_err(failed)
    }

    /// Reads the whole voyage again: how many watches are as the ship signed them, one after the other, and what is wrong. `kept` is the last
    /// seal that the ship told by radio: without it, nobody sees that the last watches are missing.
    pub fn check(&self, kept: Option<&Seal>) -> Result<(u64, Vec<String>), String> {
        let (mut good, mut faults, mut kept_is_here) = (0, Vec::new(), kept.is_none());
        each_page(&self.folder, &self.ship, &self.public_key, |watch, page| match page {
            Ok(page) => {
                good += 1;
                kept_is_here |= Some(&page.seal) == kept;
            }
            Err(why) => faults.push(format!("watch {watch}: {why}")),
        })?;
        if !kept_is_here {
            faults.push("the watch of the last seal is not here".to_owned());
        }
        Ok((good, faults))
    }

    /// The lines of one watch.
    pub fn lines(&self, watch: u64) -> Result<String, String> {
        let page = read_page(&self.folder, watch, &self.ship, &self.public_key);
        let page = page.map_err(|why| format!("watch {watch}: {why}"))?;
        Ok(String::from_utf8_lossy(&page.body).into_owned())
    }
}

fn numbers_in(said: &[u8]) -> Result<BTreeSet<u64>, CallError> {
    let said = str::from_utf8(said).ok().map(|said| said.split_terminator(' '));
    let numbers = said.and_then(|said| said.map(|number| number.parse().ok()).collect());
    numbers.ok_or_else(|| CallError::Declined("this is no list of watches".to_owned()))
}
