//! At sea: reports gather until a satellite message is full, it is sealed, and it leaves again until the satellite has it.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::collections::VecDeque;
use alloc::vec::Vec;

use bitcoin2050_zstd::{ChecksumOption, CompressionLevel, EncoderOptions, compress};

use crate::numbers;
use crate::sealed::{ADDED_BYTES, Kept, NotSealed, Saved, Sealer};

/// Whole numbers: the minute of the report, that the GPS or the satellite gives, the latitude and the longitude in hundred-thousandths of a
/// degree, which is a metre, the speed in tenths of a knot, the course in degrees, the wind in tenths of a knot, the pressure in pascals.
/// Change this line for yours.
pub type Report = [i32; 7];

/// The longest message that the modem takes. You pay for each message.
pub const LARGEST_MESSAGE_BYTES: usize = 340;
/// A new key for each message, and the last one is wiped at once: who opens the box on the bridge reads nothing of what it sent.
pub const MESSAGES_PER_KEY: u32 = 1;
/// A week without a satellite, 8 KB. After that the oldest message goes: the office sees that it is missing.
const MOST_WAITING: usize = 24;
/// At the quay the reports all say the same thing, and would never fill a message: one leaves each day all the same. So the office knows that a box that has
/// said nothing for longer is dead.
const LONGEST_SILENCE_MINUTES: i32 = 24 * 60;
/// They gather in the memory: when you measure each minute, a message leaves before they fill it.
const MOST_GATHERED: usize = 144;
/// From 7 to 10, packing takes half the memory that it takes below, for the same size.
const LEVEL: i32 = 9;
/// Every zstd frame starts with the same four bytes. Nobody pays to send them: the office puts them back.
const MAGIC_BYTES: usize = 4;

/// What did not leave yet. A cut of power takes it, unless it is written somewhere: on a computer, `aboard.rs` keeps it in a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Waiting {
    /// The reports that do not fill a message yet.
    pub gathered: Vec<Report>,
    /// Sealed, the oldest first.
    pub messages: VecDeque<Vec<u8>>,
}

pub struct Reporter<K> {
    waiting: Waiting,
    sealer: Sealer<K>,
    /// The number of the first message since the box started.
    started_at: u32,
}

impl<K: Kept> Reporter<K> {
    /// `waiting` is what you kept when the box stopped, or `Waiting::default()`.
    pub fn new(sealer: Sealer<K>, mut waiting: Waiting) -> Self {
        // All its room at once: a memory that grows needs twice the room.
        waiting.gathered.reserve_exact(MOST_GATHERED.saturating_sub(waiting.gathered.len()));
        Self { waiting, started_at: sealer.next_number(), sealer }
    }

    /// Each time that you measure. The reports leave once they fill a message, or once a day.
    pub fn add(&mut self, report: Report) -> Result<(), NotSealed<K::Error>> {
        self.waiting.gathered.push(report);
        if self.content().len() + ADDED_BYTES > LARGEST_MESSAGE_BYTES {
            // This one is too much: the others leave, and it starts the next message.
            self.waiting.gathered.pop();
            self.close_message()?;
            self.waiting.gathered.push(report);
        }
        let first = self.waiting.gathered.first().map_or(0, |first| first[0]);
        // A clock that goes back says nothing of how long the first one has waited: they leave.
        let is_recent = (0..LONGEST_SILENCE_MINUTES).contains(&report[0].saturating_sub(first));
        if self.waiting.gathered.len() >= MOST_GATHERED || !is_recent {
            self.close_message()?;
        }
        Ok(())
    }

    /// Does not wait for a full message: when the anchor drags, or water comes in.
    pub fn close_message(&mut self) -> Result<(), NotSealed<K::Error>> {
        if self.waiting.gathered.is_empty() {
            return Ok(());
        }
        let message = self.sealer.seal(&self.content())?;
        self.waiting.gathered.clear();
        if self.waiting.messages.len() == MOST_WAITING {
            self.waiting.messages.pop_front();
        }
        self.waiting.messages.push_back(message);
        Ok(())
    }

    /// Each time that the modem sees a satellite. `send` says whether the message went; if not, it is still here next time.
    /// Gives how many messages are left.
    pub fn send(&mut self, mut send: impl FnMut(&[u8]) -> bool) -> usize {
        while let Some(message) = self.waiting.messages.front() {
            if !send(message) {
                break;
            }
            self.waiting.messages.pop_front();
        }
        self.waiting.messages.len()
    }

    /// What a cut of power would take now.
    pub fn waiting(&self) -> &Waiting {
        &self.waiting
    }

    /// What a thief finds in the box, beside what waits.
    pub fn memory(&self) -> &Saved {
        self.sealer.saved()
    }

    /// How many messages the box sealed before this one since it started, then the reports. A box that starts again leaves out some numbers, and
    /// this is how the office tells those that never were from those that are lost.
    fn content(&self) -> Vec<u8> {
        let since_start = self.sealer.next_number() - self.started_at;
        let mut content = Vec::from([u8::try_from(since_start).unwrap_or(u8::MAX)]);
        content.extend(pack(&self.waiting.gathered));
        content
    }
}

fn pack(reports: &[Report]) -> Vec<u8> {
    let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
    // The seal covers everything: no need for a second checksum.
    let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
    compress(&numbers::to_bytes(reports), &options).split_off(MAGIC_BYTES)
}
