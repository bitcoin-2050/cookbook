//! On the animal: a day of positions takes a few hundred bytes, sealed, and waits for a ranger who comes near. Nobody else gets an answer.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::vec::Vec;

use bitcoin2050_zstd::{ChecksumOption, CompressionLevel, EncoderOptions, compress};

use crate::numbers;
use crate::sealed::{Direction, Kept, NotSealed, PairingKey, Refusal, Saved, Sealer, number_of};
use crate::session::{Answering, Random, Received};

/// The minute, as the GPS counts them or since the day that you like, then the latitude and the longitude in hundred-thousandths of a
/// degree, which is a metre.
pub type Fix = [i32; 3];

pub const MINUTES_PER_DAY: i32 = 24 * 60;
/// Each day has a key of its own, that the collar wipes at once: who finds one in the snow does not learn where the herd lives.
pub const MESSAGES_PER_KEY: u32 = 1;
/// The clock of the receiver and that of the collar, which the GPS keeps right, may differ by that much. An older call was recorded: an
/// answer would tell a poacher that the animal is here.
const CALL_LASTS_MINUTES: u32 = 2;
/// Then the collar hangs up, and waits for another call. Somebody may keep back what the ranger said, to hear an answer once he is gone.
const MEETING_LASTS_MINUTES: u32 = 10;
/// Three months, 40 KB. When no ranger comes for longer, the oldest day goes. Put the days in flash when you want years.
const MOST_DAYS: usize = 92;
/// From 7 to 10, packing takes half the memory that it takes below, for the same size.
const LEVEL: i32 = 9;
/// Every zstd frame starts with the same four bytes. The radio does not carry them: the receiver puts them back.
const MAGIC_BYTES: usize = 4;

/// Why the collar stays silent.
#[derive(Debug, PartialEq, Eq)]
pub enum Silent<E> {
    /// Not a ranger, or a message that came already.
    Refused(Refusal),
    /// A true call, recorded and sent again later.
    OldCall,
    /// The ranger called some time ago: this may have been kept back since. He calls again if he is still there.
    HungUp,
    /// The receiver has everything, or asks for something else than a day.
    NothingMore,
    NotSealed(NotSealed<E>),
}

pub struct Collar<K> {
    /// The days that are over, packed and sealed, in the order of their numbers.
    days: Vec<Vec<u8>>,
    today: Vec<Fix>,
    /// Today, sealed for a ranger, as far as it went.
    shown: Option<Vec<u8>>,
    sealer: Sealer<K>,
    line: Answering,
    /// The minute of the last call that was answered.
    called_at: Option<i32>,
}

impl<K: Kept> Collar<K> {
    /// The two keys come from the pairing key, that the collar does not keep: `start` seals the days, `for_sessions` speaks with the rangers.
    pub fn new(sealer: Sealer<K>, for_sessions: PairingKey) -> Self {
        let line = Answering::new(for_sessions, Direction::FromDevice);
        Self { days: Vec::new(), today: Vec::new(), shown: None, sealer, line, called_at: None }
    }

    /// Each time that the GPS finds the animal. Under trees or in a burrow it does not: nothing to add then.
    pub fn add(&mut self, fix: Fix) -> Result<(), NotSealed<K::Error>> {
        if self.today.last().is_some_and(|last| day_of(last) != day_of(&fix)) {
            let day = self.sealer.seal(&pack(&self.today))?;
            self.today.clear();
            if self.days.len() == MOST_DAYS {
                self.days.remove(0);
            }
            self.days.push(day);
        }
        self.today.push(fix);
        self.shown = None;
        Ok(())
    }

    /// Give it all that the radio hears, and the minute of now. What comes back is to send; without it, the collar must stay silent.
    pub fn hear(
        &mut self,
        message: &[u8],
        minute: i32,
        random: &Random,
    ) -> Result<Vec<u8>, Silent<K::Error>> {
        let is_now = |words: &[u8]| {
            let called_at = words.try_into().map(i32::from_be_bytes);
            called_at.is_ok_and(|called_at| called_at.abs_diff(minute) <= CALL_LASTS_MINUTES)
        };
        let is_over = |called_at: i32| called_at.abs_diff(minute) > MEETING_LASTS_MINUTES;
        if self.called_at.is_some_and(is_over) {
            self.line.hang_up();
        }
        let wanted = match self.line.open_if(message, random, is_now) {
            Ok(Received::Call { answer, .. }) => {
                self.called_at = Some(minute);
                return Ok(answer);
            }
            Ok(Received::Message { content, .. }) => content,
            Err(Refusal::Unwanted) => return Err(Silent::OldCall),
            Err(_) if self.called_at.is_some_and(is_over) => return Err(Silent::HungUp),
            Err(refusal) => return Err(Silent::Refused(refusal)),
        };
        let wanted = wanted.try_into().map(u32::from_be_bytes).map_err(|_| Silent::NothingMore)?;
        let day = self.day_from(wanted)?;
        self.line.seal(&day).map_err(|_| Silent::NothingMore)
    }

    /// What a poacher finds in a collar, beside the positions of today: the sealed days, and the two keys.
    pub fn memory(&self) -> (&[Vec<u8>], &Saved, &PairingKey) {
        (&self.days, self.sealer.saved(), self.line.pairing_key())
    }

    /// The first sealed day that has this number or a later one. Today comes last, as far as it went. The numbers go on after a cut of
    /// power, when the days begin again: the ranger still gets each new one.
    fn day_from(&mut self, wanted: u32) -> Result<Vec<u8>, Silent<K::Error>> {
        let is_wanted = |day: &&Vec<u8>| number_of(day).is_ok_and(|number| number >= wanted);
        if let Some(day) = self.days.iter().find(is_wanted) {
            return Ok(day.clone());
        }
        if self.shown.is_none() && !self.today.is_empty() {
            self.shown = Some(self.sealer.seal(&pack(&self.today)).map_err(Silent::NotSealed)?);
        }
        self.shown.as_ref().filter(is_wanted).cloned().ok_or(Silent::NothingMore)
    }
}

fn day_of(fix: &Fix) -> i32 {
    fix[0].div_euclid(MINUTES_PER_DAY)
}

fn pack(fixes: &[Fix]) -> Vec<u8> {
    let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
    // The seal covers everything: no need for a second checksum.
    let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
    compress(&numbers::to_bytes(fixes), &options).split_off(MAGIC_BYTES)
}
