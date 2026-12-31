//! On the ground: reads each drone with a key of its own, counts what never came, and gives orders that no one else can give.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::num::NonZeroU8;
use std::time::Duration;

use bitcoin2050_zstd::dictionary::{
    DictionaryError, TrainingError, TrainingMethod, TrainingOptions, TrainingSamples,
};
use bitcoin2050_zstd::{CompressionLevel, Decoder, DecoderLimits, Dictionary, train_dictionary};
use sha2::{Digest, Sha256};

use crate::device::Order;
use crate::sealed::{Direction, KEY_BYTES, PairingKey, Refusal};
use crate::session::{self, Answering, Random};

/// The four bytes that start every zstd frame, and that the drone does not send.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const LARGEST_MESSAGE_BYTES: u64 = 4 * 1024;
/// What the dictionary takes in the memory of the drone.
const DICTIONARY_BYTES: usize = 1024;
/// A dictionary is made of pieces of this length.
const SHORTEST_PIECE_BYTES: usize = 8;

pub struct Ground {
    decoder: Decoder,
    dictionary: Dictionary,
    dictionary_digest: [u8; 32],
    drones: BTreeMap<u8, Paired>,
}

struct Paired {
    line: Answering,
    lost: u32,
    /// When the first message of this flight came.
    began: Duration,
}

/// What came from a drone.
#[derive(Debug, PartialEq, Eq)]
pub enum Received {
    /// It calls before its flight: send it this.
    Call {
        answer: Vec<u8>,
    },
    /// The first message of a flight. Send this answer at once: the drone waits for it to take off.
    First {
        message: Vec<u8>,
        answer: Vec<u8>,
    },
    Message(Vec<u8>),
}

impl Ground {
    pub fn new(dictionary: &[u8]) -> Result<Self, DictionaryError> {
        Ok(Self {
            decoder: Decoder::new(DecoderLimits::for_output(LARGEST_MESSAGE_BYTES)),
            dictionary: Dictionary::parse(dictionary)?,
            dictionary_digest: Sha256::digest(dictionary).into(),
            drones: BTreeMap::new(),
        })
    }

    pub fn pair(&mut self, id: u8, key: PairingKey) {
        let line = Answering::new(key, Direction::ToDevice);
        self.drones.insert(id, Paired { line, lost: 0, began: Duration::ZERO });
    }

    /// A drone that was lost or stolen. Nothing that has its key passes any more.
    pub fn forget(&mut self, id: u8) {
        self.drones.remove(&id);
    }

    /// Give it all that the radio hears, and the time of a clock that nobody sets back, since the program started for example.
    pub fn receive(&mut self, packet: &[u8], now: Duration) -> Result<Received, Box<dyn Error>> {
        let (id, content) = packet.split_first().ok_or("an empty packet")?;
        let drone = self.drones.get_mut(id).ok_or("a drone that is not ours")?;
        let expected = drone.line.heard();
        // With two dictionaries, a message could be read as another one: no flight begins with that.
        let is_ours = |digest: &[u8]| digest == self.dictionary_digest;
        let (packed, is_first) = match drone.line.open_if(content, &random()?, is_ours) {
            // On the grass, or after a cut of power.
            Ok(session::Received::Call { answer, .. }) => {
                return Ok(Received::Call { answer: [&[*id], answer.as_slice()].concat() });
            }
            Ok(session::Received::Message { content, is_first }) => (content, is_first),
            Err(Refusal::Unwanted) => return Err("this drone holds another dictionary".into()),
            Err(refusal) => return Err(refusal.into()),
        };
        if is_first {
            drone.began = now;
        }
        let expected = if is_first { 0 } else { expected };
        drone.lost = match drone.line.heard().checked_sub(expected + 1) {
            Some(jumped) if is_first => jumped,
            Some(jumped) => drone.lost + jumped,
            None => drone.lost.saturating_sub(1), // it was only late
        };
        let mut message = Vec::new();
        let frame = [&MAGIC, packed.as_slice()].concat();
        self.decoder.decompress_into(&frame, Some(&self.dictionary), &mut message)?;
        if is_first {
            let answer = self.order(*id, Order::GoOn, now)?;
            return Ok(Received::First { message, answer });
        }
        Ok(Received::Message(message))
    }

    /// The packet that gives an order to a drone in flight, good for five seconds. It says when it was given, since the flight began: so it is
    /// obeyed even when the ground hears nothing any more. Say `GoOn` every second, to all.
    pub fn order(
        &mut self,
        id: u8,
        order: Order,
        now: Duration,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let drone = self.drones.get_mut(&id).ok_or("a drone that is not ours")?;
        let given_at = u32::try_from(now.saturating_sub(drone.began).as_millis())?;
        let content = [&[order as u8], given_at.to_be_bytes().as_slice()].concat();
        let sealed = drone.line.seal(&content).map_err(|_| "this drone is not in flight")?;
        Ok([&[id], sealed.as_slice()].concat())
    }

    /// The messages of this flight that never came.
    pub fn lost(&self, id: u8) -> u32 {
        self.drones.get(&id).map_or(0, |drone| drone.lost)
    }
}

fn random() -> Result<Random, Box<dyn Error>> {
    let mut bytes = [0; KEY_BYTES];
    getrandom::fill(&mut bytes)?;
    Ok(Random::new(bytes).map_err(|_| "the system gives no random bytes")?)
}

/// Makes the dictionary from the messages of earlier flights: a thousand or more. Each packet names its `version`.
pub fn learn(messages: &[&[u8]], version: NonZeroU8) -> Result<Vec<u8>, NotLearned> {
    let longest = messages.iter().map(|message| message.len()).max().unwrap_or(0);
    if longest < SHORTEST_PIECE_BYTES {
        return Err(NotLearned::TooShort { longest });
    }
    let options = TrainingOptions {
        dictionary_bytes: DICTIONARY_BYTES,
        dictionary_id: Some(version.into()),
        level: CompressionLevel::DEFAULT,
        ..TrainingOptions::new()
    };
    let samples = TrainingSamples::new(messages).map_err(NotLearned::Refused)?;
    let trained = train_dictionary(&samples, TrainingMethod::fast_cover(), options);
    Ok(trained.map_err(NotLearned::Refused)?.bytes)
}

/// Why there is no dictionary.
#[derive(Debug, PartialEq)]
pub enum NotLearned {
    TooShort { longest: usize },
    Refused(TrainingError),
}

impl fmt::Display for NotLearned {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { longest } => write!(
                formatter,
                "the longest message has {longest} bytes: there is something to learn from {SHORTEST_PIECE_BYTES} on"
            ),
            Self::Refused(reason) => write!(formatter, "{reason}"),
        }
    }
}

impl Error for NotLearned {}
