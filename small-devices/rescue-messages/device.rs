//! In the hand of a rescuer: a report in plain words, sealed, in as few radio messages as it can be.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::vec::Vec;

use bitcoin2050_zstd::{
    CompressionLevel, Compressor, Dictionary, EncoderDictionary, EncoderOptions,
};

use crate::sealed::{ADDED_BYTES, Kept, NotSealed, Sealer};

/// The longest message of the mesh. While one is on the air, nobody else can talk.
pub const LARGEST_MESSAGE_BYTES: usize = 237;
/// A new key for each message, wiped at once: a radio that is lost says nothing of what was said before.
pub const MESSAGES_PER_KEY: u32 = 1;
/// Under the seal, in front of each part: its place, and how many parts there are.
pub const HEADER_BYTES: usize = 2;
/// Who speaks is not under the seal: the others take the key of this radio to open it.
const WHO_BYTES: usize = 1;
const LARGEST_PART_BYTES: usize = LARGEST_MESSAGE_BYTES - WHO_BYTES - ADDED_BYTES - HEADER_BYTES;
/// What a part holds once opened: nobody opens more, and a text that repeats itself could go over it.
pub const LARGEST_TEXT_BYTES: usize = 16 * 1024;
/// The place of a part takes one byte.
const MOST_PARTS: usize = u8::MAX as usize;
/// From 7 to 10, packing takes half the memory that it takes below, for the same size.
const LEVEL: i32 = 9;
/// Every zstd frame starts with the same four bytes. The radio does not carry them: who listens puts them back.
const MAGIC_BYTES: usize = 4;

/// Why a report did not leave.
#[derive(Debug, PartialEq, Eq)]
pub enum NotSaid<E> {
    /// It takes more than 255 messages. Nobody writes that by hand: a program does, and it must cut it.
    TooLong,
    NotSealed(NotSealed<E>),
}

pub struct Speaker<K> {
    who: u8,
    sealer: Sealer<K>,
    compressor: Compressor,
    words: EncoderDictionary,
}

impl<K: Kept> Speaker<K> {
    /// `words` is a text that every radio holds: the words and the sentences of your team.
    pub fn new(who: u8, sealer: Sealer<K>, words: &str) -> Self {
        let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
        Self {
            who,
            sealer,
            // The checksum stays: a radio that holds other words would read another report without it.
            compressor: Compressor::new(EncoderOptions::new(level)),
            words: EncoderDictionary::new(&Dictionary::raw_content(words.as_bytes())),
        }
    }

    /// One message most of the time, more for a long report. Send them twice when you can: they are read once.
    pub fn say(&mut self, report: &str) -> Result<Vec<Vec<u8>>, NotSaid<K::Error>> {
        let parts = self.parts(report);
        if parts.len() > MOST_PARTS {
            return Err(NotSaid::TooLong);
        }
        let count = parts.len() as u8;
        let mut messages = Vec::new();
        for (part, packed) in (0..count).zip(parts) {
            let mut content = Vec::from([part, count]);
            content.extend(packed);
            let mut message = Vec::from([self.who]);
            message.extend(self.sealer.seal(&content).map_err(NotSaid::NotSealed)?);
            messages.push(message);
        }
        Ok(messages)
    }

    /// Each part holds as much of the report as it can.
    fn parts(&mut self, report: &str) -> Vec<Vec<u8>> {
        let mut parts = Vec::new();
        let mut left = report;
        loop {
            let mut text = start_of(left, LARGEST_TEXT_BYTES);
            let mut packed = self.pack(text);
            while packed.len() > LARGEST_PART_BYTES {
                // Too long: less text, in proportion. What is left goes in the next part.
                text = start_of(text, text.len() * LARGEST_PART_BYTES / packed.len());
                packed = self.pack(text);
            }
            parts.push(packed);
            left = &left[text.len()..];
            if left.is_empty() {
                return parts;
            }
        }
    }

    fn pack(&mut self, text: &str) -> Vec<u8> {
        let mut packed = Vec::new();
        self.compressor.compress_with_dictionary_into(text.as_bytes(), &self.words, &mut packed);
        packed.split_off(MAGIC_BYTES)
    }
}

/// The first bytes of a text, and not the half of a letter such as é, which takes two.
fn start_of(text: &str, most_bytes: usize) -> &str {
    let end = (0..=most_bytes.min(text.len())).rfind(|place| text.is_char_boundary(*place));
    &text[..end.unwrap_or(0)]
}
