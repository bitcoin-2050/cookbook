//! In the office: every report in the order in which the ship made them, each of them once.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

use bitcoin2050_zstd::{DecoderLimits, decompress};

use crate::device::{MESSAGES_PER_KEY, Report};
use crate::key_files::KeptLine;
use crate::numbers;
use crate::sealed::{Direction, Kept, Opener, Saved, number_of};

/// The four bytes that start every zstd frame, and that the ship does not send.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const MOST_OPENED_BYTES: u64 = 64 * 1024;

/// What a message held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// How many others the box sealed before it since it started: 255 for more.
    pub since_start: u8,
    pub reports: Vec<Report>,
}

/// By their number, that the seal covers and that never comes twice. The minute would not do: an alarm comes in the same one as the usual report,
/// and a box without the time counts from zero again when it starts.
pub type Messages = BTreeMap<u32, Message>;

/// A message that came just now: write it in your database under its number.
#[derive(Debug, PartialEq, Eq)]
pub struct Came<'voyage> {
    pub number: u32,
    pub message: &'voyage Message,
    /// One that the ship sealed after it was here before it.
    pub is_late: bool,
}

/// What did not come, among the messages that the ship sealed before the last one that did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Missing {
    /// The ship sealed them: ask the satellite company for them.
    pub messages: u32,
    /// The box started again, and left some numbers out. At most this many more messages were sealed before: nobody here knows.
    pub at_most_more: u32,
}

pub struct Voyage<K> {
    opener: Opener,
    kept: K,
    messages: Messages,
}

impl Voyage<KeptLine> {
    /// When your program starts, for the first time or not. `key_file` is the key of this ship, that `device-keys` made, and `messages` what your
    /// database holds.
    pub fn beside(key_file: &Path, messages: Messages) -> Result<Self, Box<dyn Error>> {
        let (saved, kept) = KeptLine::beside(key_file, Direction::FromDevice, MESSAGES_PER_KEY)?;
        Ok(Self::new(saved, kept, messages))
    }
}

impl<K: Kept> Voyage<K> {
    /// `saved` is what the pairing gave, or what `kept` wrote last.
    pub fn new(saved: Saved, kept: K, messages: Messages) -> Self {
        Self { opener: Opener::at_home(saved), kept, messages }
    }

    /// Takes a message, however late, and after a restart too. One that somebody made or changed, or that came already, is refused.
    pub fn receive(&mut self, message: &[u8]) -> Result<Came<'_>, Box<dyn Error>> {
        let number = number_of(message)?;
        let is_late = number < self.opener.next_number();
        let before = self.opener.saved().clone();
        let content = self.opener.open(message)?;
        let unpacked = unpack(&content).inspect_err(|_| {
            // The ship has another line `Report` than this office. Once they agree, this message opens.
            self.opener = Opener::at_home(before);
        })?;
        self.messages.insert(number, unpacked);
        Ok(Came { number, message: &self.messages[&number], is_late })
    }

    /// Once the message is in your database: writes that it came. In this order, a cut of power between the two loses nothing: the message is
    /// taken again when you give it again, under the same number.
    pub fn keep(&mut self) -> Result<(), K::Error> {
        self.kept.write(self.opener.saved())
    }

    pub fn kept(&self) -> &K {
        &self.kept
    }

    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    /// In the order in which the ship made them.
    pub fn reports(&self) -> impl Iterator<Item = &Report> {
        self.messages.values().flat_map(|message| &message.reports)
    }

    pub fn missing(&self) -> Missing {
        let mut missing = Missing::default();
        let mut next = 0;
        for (number, message) in &self.messages {
            let started_at = number.saturating_sub(message.since_start.into()).max(next);
            missing.at_most_more += started_at - next;
            missing.messages += number - started_at;
            next = number + 1;
        }
        missing
    }

    /// The reports whose minute is before that of the last one: the box started again without the time, and counts from there.
    pub fn clock_went_back(&self) -> impl Iterator<Item = &Report> {
        let pairs = self.reports().zip(self.reports().skip(1));
        pairs.filter(|(before, after)| after[0] < before[0]).map(|(_, after)| after)
    }

    /// Where the ship was at that minute, or just before, in degrees. Of two reports of one minute, the last one counts.
    pub fn position_at(&self, minute: i32) -> Option<(f64, f64)> {
        let before = self.reports().filter(|report| report[0] <= minute);
        let [_, latitude, longitude, ..] = before.max_by_key(|report| report[0])?;
        Some((f64::from(*latitude) / 100_000.0, f64::from(*longitude) / 100_000.0))
    }
}

fn unpack(content: &[u8]) -> Result<Message, Box<dyn Error>> {
    let (since_start, packed) = content.split_first().ok_or("a message with nothing in it")?;
    let limits = DecoderLimits::for_output(MOST_OPENED_BYTES);
    let opened = decompress(&[&MAGIC, packed].concat(), &limits, None)?;
    let reports = numbers::from_bytes(&opened).ok_or("a message with a part of a report")?;
    Ok(Message { since_start: *since_start, reports })
}
