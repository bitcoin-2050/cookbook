//! The centre gives a delivery over a private call, and the hospital asks only for the blocks that it does not have, or has damaged.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::delivery::{Delivery, Digest, List, MOST_LIST_BYTES, block_at};
use crate::files::{
    Readers, named, open_lock, open_ours_for_owner, read_small, replace, with_ending,
};
use crate::turn::take_turn;

/// Both ends say it: another program with the same keys is not this one.
pub const PURPOSE: &str = "deliveries of my-sequencing-centre v1";
const PIECE_BYTES: usize = 512 << 10;
/// How many blocks leave on one question: over a long line, nobody waits for an answer between two of them.
const BLOCKS_IN_A_QUESTION: usize = 64;

/// At the centre: answers everything that a hospital asks in a call, and gives how many bytes of blocks left. Its name comes from its key, and
/// opens its own folder alone.
pub fn answer_a_hospital(deliveries: &Path, hospital: &mut KnownPeer) -> Result<u64, CallError> {
    let folder = deliveries.join(&hospital.person().name);
    let mut open: Option<(File, Vec<(u64, u64)>)> = None;
    let mut given = 0;
    loop {
        let (word, bytes) = match hospital.hear_any() {
            Err(CallError::HungUp) => return Ok(given),
            heard => heard?,
        };
        let said = String::from_utf8_lossy(&bytes).into_owned();
        match word.as_str() {
            "list" => match open_delivery(&folder, &said) {
                Ok((signed, file, places)) => {
                    say_in_pieces(hospital, "list", &signed)?;
                    hospital.say("end", b"")?;
                    open = Some((file, places));
                }
                Err(why) => hospital.decline(&why)?,
            },
            "give" => {
                for number in said.split(' ') {
                    let block = number.parse::<usize>().ok().and_then(|number| {
                        let (file, places) = open.as_mut()?;
                        let (start, length) = *places.get(number.checked_sub(1)?)?;
                        Some(block_at(file, start, length).map_err(|error| error.to_string()))
                    });
                    match block {
                        Some(Ok(block)) => {
                            given += block.len() as u64;
                            say_in_pieces(hospital, "block", &block)?;
                            hospital.say("end", b"")?;
                        }
                        Some(Err(why)) => hospital.decline(&why)?,
                        None => hospital.decline("a list first, then the numbers of its blocks")?,
                    }
                }
            }
            _ => hospital.decline("a list, or blocks of it")?,
        }
    }
}

type Opened = (Vec<u8>, File, Vec<(u64, u64)>);

/// The centre reads its own list without a key: the hospital checks the signature.
fn open_delivery(folder: &Path, run: &str) -> Result<Opened, String> {
    const DAMAGED: &str = "the centre cannot read this delivery: tell them";
    let delivery = Delivery::at(folder, run)?;
    if !delivery.list.exists() {
        return Err("there is no delivery of this name for you".to_owned());
    }
    let signed = read_small(&delivery.list, MOST_LIST_BYTES).map_err(|_| DAMAGED)?;
    let file = File::open(&delivery.blocks).map_err(|_| DAMAGED)?;
    let places = List::places_without_a_key(&String::from_utf8_lossy(&signed)).ok_or(DAMAGED)?;
    Ok((signed, file, places))
}

fn say_in_pieces(peer: &mut KnownPeer, word: &str, bytes: &[u8]) -> Result<(), CallError> {
    bytes.chunks(PIECE_BYTES).try_for_each(|piece| peer.say(word, piece))
}

fn hear_in_pieces(peer: &mut KnownPeer, word: &str, most: usize) -> Result<Vec<u8>, CallError> {
    let mut bytes = Vec::new();
    loop {
        let (said, piece) = peer.hear_any()?;
        if said == "end" {
            return Ok(bytes);
        }
        if said != word || bytes.len() + piece.len() > most {
            return Err(CallError::Declined("the centre says something else".to_owned()));
        }
        bytes.extend(piece);
    }
}

/// Why a delivery is not here, or not whole.
#[derive(Debug)]
pub enum NotTaken {
    /// Call again: what came is kept.
    Line(CallError),
    /// Our own disk.
    Here(String),
    /// The delivery itself: calling again changes nothing.
    Refused(String),
}

impl From<CallError> for NotTaken {
    fn from(error: CallError) -> Self {
        match error {
            CallError::Declined(why) => Self::Refused(format!("the centre says no: {why}")),
            error => Self::Line(error),
        }
    }
}

impl Display for NotTaken {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line(error) => write!(text, "{error}"),
            Self::Here(why) | Self::Refused(why) => text.write_str(why),
        }
    }
}

/// What a call brought.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// Blocks that were here, as the list says, before the call.
    pub here: usize,
    pub blocks: usize,
    pub bytes: u64,
    /// Blocks that the centre gave otherwise than it signed them.
    pub refused: Vec<usize>,
}

/// The place of a delivery at the hospital. One program at a time fills it.
pub struct Shelf {
    delivery: Delivery,
    run: String,
    hospital: String,
    public_key: Vec<u8>,
    _alone: File,
}

impl Shelf {
    pub fn open(
        folder: &Path,
        (run, hospital): (&str, &str),
        public_key: &[u8],
    ) -> Result<Self, String> {
        let delivery = Delivery::at(folder, run)?;
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        let lock: PathBuf = with_ending(&delivery.blocks, ".lock");
        let alone = open_lock(&lock).map_err(|error| named(&lock, &error))?;
        if !take_turn(&alone).map_err(|error| named(&lock, &error))? {
            return Err(named(&lock, &"another program takes this delivery"));
        }
        let (run, hospital) = (run.to_owned(), hospital.to_owned());
        Ok(Self { delivery, run, hospital, public_key: public_key.to_vec(), _alone: alone })
    }

    /// Takes the list, then every block that is not here as the list says: those that never came, and those that a disk or a hand has
    /// changed since. `expected` is the line that the centre told by another way.
    pub fn take_from(
        &self,
        centre: &mut KnownPeer,
        expected: Option<&Digest>,
    ) -> Result<Taken, NotTaken> {
        centre.say("list", self.run.as_bytes())?;
        let signed = hear_in_pieces(centre, "list", MOST_LIST_BYTES)?;
        let list = self.accepted(&signed, expected).map_err(NotTaken::Refused)?;
        let here = |error: io::Error| NotTaken::Here(named(&self.delivery.blocks, &error));
        replace(&self.delivery.list, Readers::OwnerOnly, &signed).map_err(here)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        let mut file = open_ours_for_owner(&self.delivery.blocks, &options).map_err(here)?;
        // Another delivery of the same name may have been longer.
        let length = file.metadata().map_err(here)?.len();
        file.set_len(length.min(list.packed_bytes())).map_err(here)?;

        let mut missing = Vec::new();
        for (number, start, block) in list.places() {
            let bytes = block_at(&mut file, start, block.packed_bytes).map_err(here)?;
            if !block.is_right(&bytes) {
                missing.push((number, start, block));
            }
        }
        let mut taken = Taken { here: list.blocks.len() - missing.len(), ..Taken::default() };
        for some in missing.chunks(BLOCKS_IN_A_QUESTION) {
            let numbers: Vec<String> = some.iter().map(|(number, ..)| number.to_string()).collect();
            centre.say("give", numbers.join(" ").as_bytes())?;
            for (number, start, block) in some {
                let most = usize::try_from(block.packed_bytes).unwrap_or(usize::MAX);
                let bytes = hear_in_pieces(centre, "block", most)?;
                taken.bytes += bytes.len() as u64;
                if block.is_right(&bytes) {
                    let written = file.seek(SeekFrom::Start(*start));
                    written.and_then(|_| file.write_all(&bytes)).map_err(here)?;
                    taken.blocks += 1;
                } else {
                    taken.refused.push(*number);
                }
            }
        }
        file.sync_all().map_err(here)?;
        Ok(taken)
    }

    fn accepted(&self, signed: &[u8], expected: Option<&Digest>) -> Result<List, String> {
        let list = List::read(&String::from_utf8_lossy(signed), &self.public_key)?;
        if list.hospital != self.hospital {
            return Err(format!(
                "this delivery is for {}, not for {}",
                list.hospital, self.hospital
            ));
        }
        if list.run != self.run {
            return Err(format!("this is {}, not {}", list.run, self.run));
        }
        if expected.is_some_and(|expected| *expected != list.line) {
            return Err("this is not the line that the centre told".to_owned());
        }
        Ok(list)
    }
}
