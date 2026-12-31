//! Small messages that cross the queue of somebody else: five times smaller, and closed to whoever runs it.
//!
//! First compressed, then sealed: what is sealed looks like noise, and noise does not get smaller.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::Write;
use std::path::Path;

use bitcoin2050_primitives::Sha256;
use bitcoin2050_zstd::dictionary::{
    DictionaryIdOption, TrainingMethod, TrainingOptions, TrainingSamples,
};
use bitcoin2050_zstd::{
    ChecksumOption, CompressionLevel, Compressor, Decoder, DecoderLimits, Dictionary,
    EncoderDictionary, EncoderOptions, train_dictionary,
};
use zeroize::Zeroizing;

use crate::key_files::{KeptFile, with_a_check};
use crate::new_file::{Held, NewFile, hold, with_ending};
use crate::sealed::{Direction, KEY_BYTES, Kept, Opener, PairingKey, SALT_BYTES, Saved, Sealer};

/// The largest message that the receiver accepts, once opened.
pub const MAX_MESSAGE_BYTES: u64 = 64 * 1024;
/// The key changes after that many messages, and the one before is erased.
const MESSAGES_PER_KEY: u32 = 224;
/// How many others may come before a message that the queue has mixed, or brings a second time. Then it counts as lost, and its key goes: a
/// single one that never came would keep all the next ones open to who steals the receiver.
pub const MOST_LATE: u32 = 1_000;

/// In front of each message, under the seal: the start of the SHA-256 of the dictionary. The number that zstd writes there is at the start of the file
/// too: a copy that has lost its end keeps it, and opens each message as another one. The mark takes the place of this number, and no more room.
type Mark = [u8; 4];

fn mark_of(dictionary: &[u8]) -> Mark {
    let [first, second, third, fourth, ..] = Sha256::digest(dictionary);
    [first, second, third, fourth]
}

/// Learns from messages of the past what the next ones will share. Both ends hold the result, a file of 112 KB at most.
pub fn learn(past_messages: &[&[u8]]) -> Result<Vec<u8>, Box<dyn Error>> {
    let samples = TrainingSamples::new(past_messages)?;
    let trained = train_dictionary(&samples, TrainingMethod::fast_cover(), TrainingOptions::new())?;
    Ok(trained.bytes)
}

/// Makes the first key of a line between two programs, in a file for each. Carry that of the receiver there yourself, and leave no copy of
/// it here.
pub fn pair(sender: &Path, receiver: &Path) -> Result<(), Box<dyn Error>> {
    let mut bytes = Zeroizing::new([0; KEY_BYTES]);
    getrandom::fill(bytes.as_mut_slice())?;
    let key = PairingKey::new(bytes.as_slice()).map_err(|_| "the system gives no random bytes")?;
    let first = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;

    let mut lines = [NewFile::create_private(sender)?, NewFile::create_private(receiver)?];
    for line in &mut lines {
        line.write_all(&with_a_check(&first.to_bytes()))?;
    }
    lines.into_iter().try_for_each(NewFile::keep)?;
    Ok(())
}

/// The present key of a line, and the lock that keeps a second program away: two that sealed under one number would open both messages.
/// A file that is gone is an error, and not a new start: the numbers would come again.
fn open_line(line: &Path) -> Result<(Saved, KeptFile, Held), Box<dyn Error>> {
    let lock = hold(&with_ending(line, ".lock"))?;
    let kept = KeptFile(line.to_owned());
    let saved = kept.saved()?;
    let saved = saved.ok_or_else(|| format!("{}: no such line, pair both ends", line.display()))?;
    Ok((saved, kept, lock))
}

/// Keep one for the life of your program: it reads the dictionary once.
pub struct Sender {
    compressor: Compressor,
    dictionary: EncoderDictionary,
    mark: Mark,
    sealer: Sealer<KeptFile>,
    _lock: Held,
}

impl Sender {
    pub fn new(dictionary: &[u8], line: &Path) -> Result<Self, Box<dyn Error>> {
        // Level 19 costs little on 300 bytes. The seal sees any damage on the way, and the mark another dictionary: no need of the checksum of zstd too.
        let level = CompressionLevel::new(19)?;
        let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
        let mark = mark_of(dictionary);
        let dictionary = EncoderDictionary::parse(dictionary)?;
        let dictionary = dictionary.naming_in_frames(DictionaryIdOption::Omitted);
        let (saved, kept, lock) = open_line(line)?;
        let sealer = Sealer::new(saved, kept);
        Ok(Self { compressor: Compressor::new(options), dictionary, mark, sealer, _lock: lock })
    }

    /// What goes in the queue. A message that the receiver would refuse is refused here, while you still have it.
    pub fn pack(&mut self, message: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        if message.len() as u64 > MAX_MESSAGE_BYTES {
            let bytes = message.len();
            return Err(format!("a message of {bytes} bytes, {MAX_MESSAGE_BYTES} at most").into());
        }
        let mut packed = Vec::new();
        self.compressor.compress_with_dictionary_into(message, &self.dictionary, &mut packed);
        // Should the file of the line be put back as it was, with a snapshot of the server, its numbers come again. No message is sealed twice in
        // the same way all the same.
        let mut salt = [0; SALT_BYTES];
        getrandom::fill(&mut salt)?;
        Ok(self.sealer.seal_salted(salt, &[&self.mark[..], &packed].concat())?)
    }
}

pub struct Receiver {
    decoder: Decoder,
    dictionary: Dictionary,
    mark: Mark,
    opener: Opener,
    kept: KeptFile,
    _lock: Held,
}

impl Receiver {
    pub fn new(dictionary: &[u8], line: &Path) -> Result<Self, Box<dyn Error>> {
        let decoder = Decoder::new(DecoderLimits::for_output(MAX_MESSAGE_BYTES));
        let mark = mark_of(dictionary);
        let dictionary = Dictionary::parse(dictionary)?;
        let (saved, kept, lock) = open_line(line)?;
        let opener = Opener::waiting_for(saved, MOST_LATE).salted();
        Ok(Self { decoder, dictionary, mark, opener, kept, _lock: lock })
    }

    /// The message, if it comes from the sender, as it was sent, for the first time.
    pub fn open(&mut self, sealed: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        let content = self.opener.open(sealed)?;
        let packed = content.strip_prefix(&self.mark).ok_or(
            "packed with another dictionary than the one here: give both ends the same file",
        )?;
        let mut message = Vec::new();
        self.decoder.decompress_into(packed, Some(&self.dictionary), &mut message)?;
        Ok(message)
    }

    /// Writes how far it went. Call it once what you received is in your database: after a restart, the messages from here on are taken.
    pub fn keep(&mut self) -> Result<(), Box<dyn Error>> {
        Ok(self.kept.write(self.opener.saved())?)
    }
}
