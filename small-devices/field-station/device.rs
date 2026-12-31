//! In the field: the readings of an hour leave in one LoRa message, sealed, and those that the server did not receive leave again.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::vec::Vec;

use bitcoin2050_zstd::{ChecksumOption, CompressionLevel, EncoderOptions, compress};

use crate::numbers;
use crate::sealed::{ADDED_BYTES, Kept, NotSealed, Saved, Sealer};

/// Whole numbers, one for each sensor: the minute of the reading, that LoRaWAN gives when it is asked, the moisture of the soil in tenths of a percent, its temperature
/// and that of the air in hundredths of a degree, the humidity in tenths of a percent, the pressure in pascals, the battery in
/// millivolts. Yours has other sensors? Change this line.
pub type Reading = [i32; 7];

/// A new key for each message, and the last one is wiped once it is answered: a station that is stolen says nothing of what it sent.
pub const MESSAGES_PER_KEY: u32 = 1;
/// From 7 to 10, packing takes half the memory that it takes below, for the same size.
const LEVEL: i32 = 9;
/// Every zstd frame starts with the same four bytes. The radio does not carry them: the server puts them back.
const MAGIC_BYTES: usize = 4;
pub const READINGS_PER_MESSAGE: usize = 60;
/// Then a new message is made. The server may have started again, and lost the answer to this one.
const TRIES_OF_A_MESSAGE: u32 = 3;
/// A day of readings, 40 KB. When the gateway is silent for longer, the oldest go.
const MOST_WAITING: usize = 24 * 60;

pub struct FieldStation<K> {
    /// The number that the next message had when this station started. No other start of it has the same one, or nothing was said between the two.
    start: u32,
    waiting: Vec<Reading>,
    /// How many readings came before the oldest of these, since the start.
    first_place: u32,
    /// How many of them are in the message that waits for an answer.
    in_message: usize,
    tries: u32,
    sealer: Sealer<K>,
}

impl<K: Kept> FieldStation<K> {
    pub fn new(sealer: Sealer<K>) -> Self {
        // All its room at once: a memory that grows needs twice the room, on the day when the gateway is out.
        let waiting = Vec::with_capacity(MOST_WAITING);
        Self {
            start: sealer.next_number(),
            waiting,
            first_place: 0,
            in_message: 0,
            tries: 0,
            sealer,
        }
    }

    /// Every minute.
    pub fn add(&mut self, reading: Reading) {
        if self.waiting.len() == MOST_WAITING {
            self.waiting.remove(0);
            self.first_place += 1;
            self.in_message = self.in_message.saturating_sub(1);
        }
        self.waiting.push(reading);
    }

    /// Every hour. `exchange` gives a message to the radio, and gives back what the radio heard after it. When this is not the answer of the
    /// server, the readings wait for the next hour. The radio knows how long a message may be today.
    pub fn send_waiting(
        &mut self,
        largest_message_bytes: usize,
        mut exchange: impl FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<(), NotSealed<K::Error>> {
        while !self.waiting.is_empty() {
            let message = self.next_message(largest_message_bytes)?;
            let heard = exchange(&message);
            if heard.is_none_or(|answer| self.sealer.open_answer(&answer).is_err()) {
                break; // the same message leaves again in the next hour
            }
            self.waiting.drain(..self.in_message);
            self.first_place += self.in_message as u32;
            if self.waiting.len() < READINGS_PER_MESSAGE {
                break; // the few that did not fit leave in the next hour
            }
        }
        Ok(())
    }

    /// What a thief finds in the station, beside the readings that still wait.
    pub fn memory(&self) -> &Saved {
        self.sealer.saved()
    }

    /// The message that got no answer, or a new one.
    fn next_message(
        &mut self,
        largest_message_bytes: usize,
    ) -> Result<Vec<u8>, NotSealed<K::Error>> {
        self.tries += 1;
        let may_leave_again = self.tries <= TRIES_OF_A_MESSAGE;
        let fits = |message: &&[u8]| may_leave_again && message.len() <= largest_message_bytes;
        if let Some(message) = self.sealer.unanswered().filter(fits) {
            return Ok(message.to_vec());
        }
        let (count, packed) = self.fill(largest_message_bytes.saturating_sub(ADDED_BYTES));
        self.in_message = count;
        self.tries = 1;
        self.sealer.ask(&packed)
    }

    /// The oldest readings, as many as fit, and how many they are.
    fn fill(&self, room_bytes: usize) -> (usize, Vec<u8>) {
        let messages_since_start = self.sealer.next_number().wrapping_sub(self.start);
        let name = Name { messages_since_start, first_place: self.first_place };
        let mut count = self.waiting.len().min(READINGS_PER_MESSAGE);
        loop {
            let packed = pack(name, self.waiting.get(..count).unwrap_or_default());
            if packed.len() <= room_bytes || count == 1 {
                return (count, packed);
            }
            count = (count * room_bytes / packed.len()).max(1);
        }
    }
}

/// What makes a reading itself, and no other one that says the same: a calm night, or fresh batteries, give the same numbers again. The server adds
/// the number of the message, that travels with it.
#[derive(Clone, Copy)]
struct Name {
    messages_since_start: u32,
    first_place: u32,
}

/// The name of the first reading in two to five bytes, then all of them, compressed when this makes them smaller.
fn pack(name: Name, readings: &[Reading]) -> Vec<u8> {
    let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
    // The seal covers everything: no need for a second checksum.
    let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
    let numbers = numbers::to_bytes(readings);
    let compressed = compress(&numbers, &options).split_off(MAGIC_BYTES);
    let is_compressed = compressed.len() < numbers.len();

    let mut packed = Vec::with_capacity(compressed.len() + 2 * size_of::<u32>());
    numbers::push(&mut packed, name.messages_since_start << 1 | u32::from(is_compressed));
    numbers::push(&mut packed, name.first_place);
    packed.extend(if is_compressed { compressed } else { numbers });
    packed
}
