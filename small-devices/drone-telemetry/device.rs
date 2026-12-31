//! On the drone: what it says leaves small and sealed, and an order is obeyed when it comes from its ground station, once, and in time.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::vec::Vec;
use core::time::Duration;

use bitcoin2050_zstd::dictionary::DictionaryError;
use bitcoin2050_zstd::{
    ChecksumOption, CompressionLevel, Compressor, EncoderDictionary, EncoderOptions,
};
use sha2::{Digest, Sha256};

use crate::sealed::{Direction, PairingKey, Refusal, Saved};
use crate::session::{self, Calling, NotSaid, Random};

/// The smallest packets for the least memory: the fast levels want larger tables.
const LEVEL: i32 = 9;
/// Every zstd frame starts with the same four bytes. The radio does not carry them: the ground puts them back.
const MAGIC_BYTES: usize = 4;
/// An order, then when it was given, in milliseconds since the flight began.
const ORDER_BYTES: usize = 1 + 4;
/// Later than that, an order is too old: somebody may have kept it back, to let it go at the worst moment.
const ORDER_LASTS: Duration = Duration::from_secs(5);
/// The two clocks of a flight start with it, the one of the ground a moment after that of the drone. More than this between them, and the
/// drone calls again: somebody kept the first message back.
const CLOCKS_DIFFER: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The ground is there, and it hears the drone. It says so when the flight begins, then every second.
    GoOn = 0,
    ReturnHome = 1,
    Land = 2,
    Hold = 3,
}

/// What the drone has to do now.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    /// The ground answered the call: say something, for it to know that this call is no old one.
    Answered,
    /// The ground hears the drone, that may take off. It comes again every second: without it, the drone calls, then comes home.
    Ready,
    Order(Order),
}

/// Why nothing was done. Say nothing by radio: it would help who tries.
#[derive(Debug, PartialEq, Eq)]
pub enum Ignored {
    ForAnotherDrone,
    /// Not said by the ground, or said already.
    Refused(Refusal),
    TooLate,
    /// The ground knows an order that this drone does not.
    Unknown,
}

pub struct Drone {
    id: u8,
    compressor: Compressor,
    dictionary: EncoderDictionary,
    /// The SHA-256 of the dictionary, that the call says: a ground that holds another one does not answer, and the drone stays on the grass.
    dictionary_digest: [u8; 32],
    line: Calling,
    /// When the ground answered the call: the flight begins there.
    began: Duration,
    is_ready: bool,
}

impl Drone {
    /// The dictionary is a file that the ground holds too. The pairing key came by cable.
    pub fn new(
        id: u8,
        pairing_key: PairingKey,
        dictionary: &[u8],
    ) -> Result<Self, DictionaryError> {
        let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
        // The seal covers everything: no need for a second checksum.
        let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
        Ok(Self {
            id,
            compressor: Compressor::new(options),
            dictionary: EncoderDictionary::parse(dictionary)?,
            dictionary_digest: Sha256::digest(dictionary).into(),
            line: Calling::new(pairing_key, Direction::FromDevice),
            began: Duration::ZERO,
            is_ready: false,
        })
    }

    /// Before each flight, and in the air when the ground is silent for three seconds: the packet that asks it for a new key. Send the same
    /// one again until `hear` says `Answered`.
    pub fn call(&mut self, random: Random) -> Option<Vec<u8>> {
        let call = self.line.call(random, &self.dictionary_digest)?;
        Some(self.packet(&call))
    }

    /// The packet for the radio: which drone speaks, then its message, made small, then sealed.
    pub fn say(&mut self, message: &[u8]) -> Result<Vec<u8>, NotSaid> {
        let mut packed = Vec::new();
        self.compressor.compress_with_dictionary_into(message, &self.dictionary, &mut packed);
        let sealed = self.line.seal(packed.get(MAGIC_BYTES..).unwrap_or_default())?;
        Ok(self.packet(&sealed))
    }

    /// Give it all that the radio hears, and the time since the power came. What comes back is to do now.
    pub fn hear(&mut self, packet: &[u8], now: Duration) -> Result<Heard, Ignored> {
        let message = packet.strip_prefix(&[self.id]).ok_or(Ignored::ForAnotherDrone)?;
        match self.line.open(message).map_err(Ignored::Refused)? {
            session::Heard::Ready => {
                (self.began, self.is_ready) = (now, false);
                Ok(Heard::Answered)
            }
            session::Heard::Message(content) => {
                // The first word of the ground comes at once: the two clocks start together.
                let lasts = if self.is_ready { ORDER_LASTS } else { CLOCKS_DIFFER };
                let order = order(&content, now.saturating_sub(self.began), lasts)?;
                self.is_ready = true;
                Ok(if order == Order::GoOn { Heard::Ready } else { Heard::Order(order) })
            }
        }
    }

    /// What the memory of the drone holds of this flight, for who finds it in a field.
    pub fn memory(&self) -> Option<&Saved> {
        self.line.memory()
    }

    fn packet(&self, content: &[u8]) -> Vec<u8> {
        [&[self.id], content].concat()
    }
}

/// `now` is the time since the flight began.
fn order(content: &[u8], now: Duration, lasts: Duration) -> Result<Order, Ignored> {
    let content: [u8; ORDER_BYTES] = content.try_into().map_err(|_| Ignored::Unknown)?;
    let [order, given_at @ ..] = content;
    let given_at = Duration::from_millis(u32::from_be_bytes(given_at).into());
    if now.saturating_sub(given_at) > lasts {
        return Err(Ignored::TooLate);
    }
    match order {
        0 => Ok(Order::GoOn),
        1 => Ok(Order::ReturnHome),
        2 => Ok(Order::Land),
        3 => Ok(Order::Hold),
        _ => Err(Ignored::Unknown),
    }
}
