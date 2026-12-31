//! On the server: the readings of every message, in the order in which the station measured them, each of them once, and an answer that only the
//! station reads.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

use bitcoin2050_zstd::{DecoderLimits, decompress};

use crate::device::{MESSAGES_PER_KEY, Reading};
use crate::key_files::KeptLine;
use crate::numbers;
use crate::sealed::{Direction, Kept, Opener, Saved, number_of};

/// The four bytes that start every zstd frame, and that the station does not send.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
/// What a message may hold once opened.
const MOST_OPENED_BYTES: u64 = 16 * 1024;

/// By the start of the station that measured them, then by their place since this start: the station says both. Said again in another message, a reading
/// has the same name. The minute would not do, nor the numbers themselves: a station without the time counts from zero again when its batteries are
/// changed, and a calm night says the same as the one before.
pub type Readings = BTreeMap<(u32, u32), Reading>;

/// Two readings that follow each other here, and that did not follow each other in the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hole {
    /// The minutes between these two never came: the gateway was silent for more than a day, or the station had no power.
    Between(i32, i32),
    /// The minutes went back from the first one to the second one: the station started again without the time. Nobody knows how long it was without
    /// power, and what waited in its memory is lost.
    StartedAgain(i32, i32),
}

pub struct Field<K> {
    opener: Opener,
    pub kept: K,
    readings: Readings,
}

impl Field<KeptLine> {
    /// When your server starts, for the first time or not. `key_file` is the key of this station, that `device-keys` made, and `readings` what your
    /// database holds.
    pub fn beside(key_file: &Path, readings: Readings) -> Result<Self, Box<dyn Error>> {
        let (saved, kept) = KeptLine::beside(key_file, Direction::FromDevice, MESSAGES_PER_KEY)?;
        Ok(Self::new(saved, kept, readings))
    }
}

impl<K: Kept<Error: Error + 'static>> Field<K> {
    /// `saved` is what the pairing gave, or what `kept` wrote last. `readings` is what your database holds: those of the last day are enough.
    pub fn new(saved: Saved, kept: K, readings: Readings) -> Self {
        Self { opener: Opener::at_home(saved), kept, readings }
    }

    /// Takes a message, and gives the answer to send back at once: without it, the station sends these readings again. `write` puts the new ones in your
    /// database before that. When it gives an error, a disk that is full for example, there is no answer, and the station keeps them.
    pub fn receive_in_database(
        &mut self,
        message: &[u8],
        write: impl FnOnce(&Readings) -> Result<(), Box<dyn Error>>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        if let Some(answer) = self.opener.answer_again(message) {
            return Ok(answer.to_vec()); // it did not hear the answer
        }
        let number = number_of(message)?;
        let before = self.opener.saved().clone();
        let content = self.opener.open(message)?;
        let said = unpack(number, &content).map(|said| self.not_there_yet(said));
        let new = said.and_then(|new| write(&new).map(|()| new)).inspect_err(|_| {
            // It is not in your database, or the station has another line `Reading` than this server. This message opens again when it comes again.
            self.opener = Opener::at_home(before);
        })?;
        self.readings.extend(new);
        // The readings are in your database. `answer` now writes in `kept` that they came, before it gives the answer.
        Ok(self.opener.answer(b"", &mut self.kept)?)
    }

    /// The same without a database, to try it: the readings stay in the memory, and a server that stops loses them, while the station has thrown them away.
    pub fn receive(&mut self, message: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        self.receive_in_database(message, |_| Ok(()))
    }

    /// After three tries without an answer, the station says the same readings in a message that has another number.
    fn not_there_yet(&self, said: Readings) -> Readings {
        said.into_iter().filter(|(name, _)| !self.readings.contains_key(name)).collect()
    }

    /// In the order in which the station measured them.
    pub fn readings(&self) -> impl Iterator<Item = &Reading> {
        self.readings.values()
    }

    /// The same, by their name, as your database has them.
    pub fn by_name(&self) -> &Readings {
        &self.readings
    }

    /// What is missing between the first reading and the last one, for a station that measures every so many minutes.
    pub fn holes(&self, minutes_between: u32) -> Vec<Hole> {
        let pairs = self.readings().zip(self.readings().skip(1));
        pairs
            .map(|(before, after)| (before[0], after[0]))
            .filter_map(|(before, after)| {
                if after < before {
                    return Some(Hole::StartedAgain(before, after));
                }
                (after.abs_diff(before) > minutes_between).then_some(Hole::Between(before, after))
            })
            .collect()
    }
}

/// The readings of the message that has this number, each with its name.
pub fn unpack(number: u32, content: &[u8]) -> Result<Readings, Box<dyn Error>> {
    let (since_start, after) = numbers::take(content).ok_or("a message without a start")?;
    let (first_place, packed) = numbers::take(after).ok_or("a message without a place")?;
    let start = number.checked_sub(since_start >> 1).ok_or("a start after the message")?;
    let is_compressed = since_start & 1 == 1;
    let opened = if is_compressed {
        decompress(&[&MAGIC, packed].concat(), &DecoderLimits::for_output(MOST_OPENED_BYTES), None)?
    } else {
        packed.to_vec()
    };
    let readings = numbers::from_bytes(&opened).ok_or("a message with a part of a reading")?;
    let names = (first_place..).map(|place| (start, place));
    Ok(names.zip(readings).collect())
}
