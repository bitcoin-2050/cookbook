//! In the device: a new version comes by radio, block by block, beside the one that runs. It starts when all of it is there, signed by you,
//! and newer than what runs.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::vec::Vec;

use bitcoin2050_shrincs::{PublicKey, verify};
use bitcoin2050_zstd::{DecodeError, DecoderLimits, decompress_against};
use sha2::{Digest, Sha256};

use crate::sealed::{Direction, PairingKey, Refusal};
use crate::session::{Calling, Heard, NotSaid, Random};

/// What a flash chip erases at once. It is also all that the device holds in memory of the new version.
pub const BLOCK_BYTES: usize = 4096;
/// The number of the block, in front of what it holds.
pub const NUMBER_BYTES: usize = 2;
/// The four bytes that start every zstd frame, and that the radio does not carry.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const DIGEST_BYTES: usize = 32;
/// What the server says first: the number of the version, its length and its SHA-256, then the signature of these three. So nothing is erased
/// for a version that is not yours.
pub const OFFER_BYTES: usize = 4 + 4 + DIGEST_BYTES;
/// That of a signature that needs no state. The short ones, from 548 bytes, are taken too.
pub const LONGEST_SIGNATURE_BYTES: usize = 5_777;
/// What the signature is for: nothing else that this key signs is taken for a version. Write the name of your device.
pub const PURPOSE: &[u8] = b"firmware-update v3";
/// How many blocks a device asks for at once.
pub const BLOCKS_PER_REQUEST: usize = 32;

/// The half of the flash that does not run. Write these seven functions with the driver of your chip.
///
/// A program needs all its sectors, and one that is worn out cannot be left out. Do nothing about it here: the SHA-256 of the whole says it, with
/// `NotWhole`, and the device stays on the version that runs.
pub trait Spare {
    type Error;

    /// How long a version may be. What comes after this half, the keys for example, is not for it.
    fn room(&self) -> usize;
    /// Erases the place of a block, then writes it.
    fn write(&mut self, block: u16, bytes: &[u8]) -> Result<(), Self::Error>;
    /// The first bytes of this half. A microcontroller reads its flash as memory: nothing is copied.
    fn bytes(&self, length: usize) -> &[u8];
    /// A sector apart: the number of the version that is coming, then four bytes for each block, that become zeros once it is there.
    fn mark(&mut self, block: u16) -> Result<(), Self::Error>;
    fn is_marked(&self, block: u16) -> bool;
    /// The version that these marks are about.
    fn version(&self) -> Option<u32>;
    /// Erases the marks, and writes the number of another version.
    fn start(&mut self, version: u32) -> Result<(), Self::Error>;
}

/// Why something that came was not taken.
#[derive(Debug)]
pub enum NotTaken<E> {
    /// Not said by your server, or said already.
    Refused(Refusal),
    /// A version that is not newer than the one that runs. It may be a true one of yours, whose hole somebody wants to open again.
    OldVersion,
    /// What was announced is not signed by you. Nothing was erased.
    NotSigned,
    /// A version of yours that does not fit in this half of the flash. Nothing was erased.
    TooLong,
    /// A block before the version was announced, or a block that this version does not have.
    NotExpected,
    /// Made from another version than the one that runs here.
    Damaged(DecodeError),
    /// Every block is there, and the whole is not the version that you signed. The marks are erased, and it starts over.
    NotWhole,
    /// The chip refused.
    Flash(E),
}

/// What the device does next.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Wait,
    /// Send this message.
    Say(Vec<u8>),
    /// Tell the loader of your chip to start on the other half.
    Start,
}

struct Offer {
    version: u32,
    length: usize,
    digest: [u8; DIGEST_BYTES],
}

impl Offer {
    fn blocks(&self) -> u16 {
        u16::try_from(self.length.div_ceil(BLOCK_BYTES)).unwrap_or(u16::MAX)
    }
}

pub struct Updater<'flash, S> {
    running: &'flash [u8],
    spare: S,
    public_key: PublicKey,
    line: Calling,
    offer: Option<Offer>,
    /// The blocks asked for, that did not come yet.
    asked: usize,
}

impl<'flash, S: Spare> Updater<'flash, S> {
    /// `running` is the version that runs, where it is in the flash. After a cut of power, what was written stays written.
    pub fn new(
        running: &'flash [u8],
        spare: S,
        pairing_key: PairingKey,
        public_key: PublicKey,
    ) -> Self {
        let line = Calling::new(pairing_key, Direction::FromDevice);
        Self { running, spare, public_key, line, offer: None, asked: 0 }
    }

    /// Once a day: asks the server whether there is something new. The call says which version runs.
    pub fn call(&mut self, random: Random) -> Option<Vec<u8>> {
        self.offer = None;
        self.line.call(random, &version_of(self.running)?.to_be_bytes())
    }

    /// Give it all that comes.
    pub fn hear(&mut self, message: &[u8]) -> Result<Next, NotTaken<S::Error>> {
        match self.line.open(message).map_err(NotTaken::Refused)? {
            Heard::Ready => return Ok(self.ask(&[])),
            Heard::Message(content) if self.offer.is_none() => self.take_offer(&content)?,
            Heard::Message(content) => {
                self.take_block(&content)?;
                self.asked = self.asked.saturating_sub(1);
                if self.asked > 0 {
                    return Ok(Next::Wait);
                }
            }
        }
        self.ask_or_start()
    }

    /// Nothing came for a while: some blocks were lost, and are asked again.
    pub fn ask_again(&mut self) -> Result<Next, NotTaken<S::Error>> {
        if self.offer.is_some() { self.ask_or_start() } else { Ok(self.ask(&[])) }
    }

    fn take_offer(&mut self, content: &[u8]) -> Result<(), NotTaken<S::Error>> {
        let (signed, signature) =
            content.split_first_chunk::<OFFER_BYTES>().ok_or(NotTaken::NotExpected)?;
        let (numbers, _) = signed.as_chunks();
        let [version, length] = [numbers[0], numbers[1]].map(u32::from_be_bytes);
        let digest = *signed.last_chunk().ok_or(NotTaken::NotExpected)?;
        if version_of(self.running).is_none_or(|running| version <= running) {
            return Err(NotTaken::OldVersion);
        }
        if signature.len() > LONGEST_SIGNATURE_BYTES {
            return Err(NotTaken::NotSigned);
        }
        let public_key = self.public_key.to_bytes();
        verify(signed, signature, PURPOSE, &public_key).map_err(|_| NotTaken::NotSigned)?;
        let length = length as usize;
        if length > self.spare.room() {
            return Err(NotTaken::TooLong);
        }
        // From here on, it is a version of yours, newer than what runs, and that fits.
        if self.spare.version() != Some(version) {
            self.spare.start(version).map_err(NotTaken::Flash)?;
        }
        self.offer = Some(Offer { version, length, digest });
        Ok(())
    }

    fn take_block(&mut self, message: &[u8]) -> Result<(), NotTaken<S::Error>> {
        let limits = DecoderLimits::for_output((NUMBER_BYTES + BLOCK_BYTES) as u64);
        let opened = decompress_against(&[&MAGIC, message].concat(), self.running, &limits)
            .map_err(NotTaken::Damaged)?;
        let (number, bytes) = opened.split_first_chunk().ok_or(NotTaken::NotExpected)?;
        let number = u16::from_be_bytes(*number);
        if self.offer.as_ref().is_none_or(|offer| number >= offer.blocks()) {
            return Err(NotTaken::NotExpected);
        }
        self.spare.write(number, bytes).map_err(NotTaken::Flash)?;
        self.spare.mark(number).map_err(NotTaken::Flash)
    }

    fn ask_or_start(&mut self) -> Result<Next, NotTaken<S::Error>> {
        let Some(offer) = &self.offer else {
            return Ok(Next::Wait);
        };
        let missing: Vec<u16> = (0..offer.blocks())
            .filter(|block| !self.spare.is_marked(*block))
            .take(BLOCKS_PER_REQUEST)
            .collect();
        if !missing.is_empty() {
            return Ok(self.ask(&missing));
        }
        // You signed the digest of the whole program. Its number is in its last bytes too: the device reads it there once it runs.
        let whole = self.spare.bytes(offer.length);
        let is_the_one = Sha256::digest(whole).as_slice() == offer.digest;
        if is_the_one && version_of(whole) == Some(offer.version) {
            return Ok(Next::Start);
        }
        let version = offer.version;
        self.offer = None;
        self.spare.start(version).map_err(NotTaken::Flash)?;
        Err(NotTaken::NotWhole)
    }

    /// The numbers of the blocks that are missing. An empty list asks for the offer.
    fn ask(&mut self, blocks: &[u16]) -> Next {
        self.asked = blocks.len();
        let numbers: Vec<u8> = blocks.iter().flat_map(|block| block.to_be_bytes()).collect();
        match self.line.seal(&numbers) {
            Ok(message) => Next::Say(message),
            Err(NotSaid::NoSession | NotSaid::KeyWornOut) => Next::Wait,
        }
    }
}

/// The number of a version, in its last four bytes.
pub fn version_of(program: &[u8]) -> Option<u32> {
    program.last_chunk().map(|number| u32::from_be_bytes(*number))
}
