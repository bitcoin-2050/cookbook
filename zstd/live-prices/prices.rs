//! Messages that follow each other in one compressed stream, inside an encrypted call: each one uses those before it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::io::{self, BufRead, Read, Write};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bitcoin2050_private_line::{CallError, KnownPeer, Person};
use bitcoin2050_zstd::stream::{read::Decoder, write::Encoder};
use bitcoin2050_zstd::{
    CompressionLevel, CompressionParameter, CompressionParameters, DecompressionParameter,
    DecompressionParameters,
};

/// Both ends give it, so that a call to this program is worth nothing in another one.
pub const PURPOSE: &str = "live-prices v2";
/// 2 to the power of 18, 256 KB: how far back a message finds what it repeats.
const WINDOW_LOG: u32 = 18;
/// The longest message. A follower that accepted more would let the server fill its memory.
const LONGEST_MESSAGE_BYTES: usize = 4096;

/// How many calls one key may have at once: two offices, and a program that has just started again. The server has `MOST_CALLS` places in
/// all, and one follower that calls again and again, or lends its key, would take those of the others.
pub const MOST_CALLS_EACH: usize = 4;

/// The calls of each key at this moment.
#[derive(Clone, Default)]
pub struct Places(Arc<Mutex<HashMap<Vec<u8>, usize>>>);

/// It is free once this goes.
pub struct Place {
    places: Places,
    key: Vec<u8>,
}

impl Places {
    /// Nothing for a key that has all of its own.
    pub fn take(&self, person: &Person) -> Option<Place> {
        let key = person.key.to_bytes().to_vec();
        let mut calls = self.calls();
        let own = calls.entry(key.clone()).or_default();
        if *own >= MOST_CALLS_EACH {
            return None;
        }
        *own += 1;
        Some(Place { places: self.clone(), key })
    }

    fn calls(&self) -> MutexGuard<'_, HashMap<Vec<u8>, usize>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut calls = self.places.calls();
        if let Some(own) = calls.get_mut(&self.key) {
            *own -= 1;
        }
    }
}

/// The side that has something to say. One for each follower.
pub struct PriceSender {
    follower: KnownPeer,
    /// What it writes goes in memory, then in the call.
    encoder: Encoder<'static, Vec<u8>>,
}

impl PriceSender {
    pub fn new(follower: KnownPeer) -> Result<Self, Box<dyn Error>> {
        let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
        parameters.set(CompressionParameter::WindowLog(Some(WINDOW_LOG)))?;
        Ok(Self { follower, encoder: Encoder::with_parameters(Vec::new(), &parameters) })
    }

    /// Sends all the messages that are ready, each on one line. Without `flush`, they would wait for others.
    pub fn send(&mut self, messages: &[String]) -> Result<(), Box<dyn Error>> {
        if messages.is_empty() {
            return Ok(()); // a moment when nothing is new
        }
        // Known here, by name, and not at the other end by a call that falls.
        if let Some(refused) = messages.iter().find(|message| !fits_on_a_line(message)) {
            let start: String = refused.chars().take(40).collect();
            let limit = format!("{LONGEST_MESSAGE_BYTES} bytes at most, on one line");
            return Err(format!("a message of {} bytes, {start:?}…: {limit}", refused.len()).into());
        }
        for message in messages {
            writeln!(self.encoder, "{message}")?;
        }
        self.encoder.flush()?;
        let packed = std::mem::take(self.encoder.get_mut());
        Ok(self.follower.say("prices", &packed)?)
    }

    /// Says that there is nothing more, and waits until the follower has heard it. They tell it from a line that was cut.
    pub fn close(mut self) -> Result<(), Box<dyn Error>> {
        self.follower.say("prices", &self.encoder.finish()?)?;
        Ok(self.follower.hang_up()?)
    }
}

fn fits_on_a_line(message: &str) -> bool {
    message.len() <= LONGEST_MESSAGE_BYTES && !message.contains('\n')
}

/// The side that listens.
pub struct Follower {
    decoder: Decoder<'static, Arriving>,
}

impl Follower {
    /// The limit is on each message and on the memory, not on the whole: a call may last for weeks.
    pub fn new(server: KnownPeer) -> Result<Self, Box<dyn Error>> {
        let mut limits = DecompressionParameters::default();
        limits.set(DecompressionParameter::WindowLogMax(WINDOW_LOG))?;
        let arriving = Arriving { server, piece: io::Cursor::default() };
        Ok(Self { decoder: Decoder::with_parameters(arriving, &limits, None) })
    }

    /// Waits for the next message. `None` once the server has said everything.
    pub fn next_message(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        let longest_line = LONGEST_MESSAGE_BYTES as u64 + 1; // with its end
        let bytes = self.decoder.by_ref().take(longest_line).read_line(&mut line)?;
        if bytes == 0 {
            return Ok(None);
        }
        match line.strip_suffix('\n') {
            Some(message) => Ok(Some(message.to_owned())),
            None => Err(io::Error::other("a message is too long, or cut")),
        }
    }
}

/// The packed bytes, one after the other, as they come out of the call.
struct Arriving {
    server: KnownPeer,
    piece: io::Cursor<Vec<u8>>,
}

impl Read for Arriving {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            let count = self.piece.read(buffer)?;
            if count > 0 || buffer.is_empty() {
                return Ok(count);
            }
            // For the decoder, no byte is the end: only a goodbye is one, and not a piece that holds nothing.
            self.piece = match self.server.hear("prices") {
                Ok(piece) => io::Cursor::new(piece),
                Err(CallError::HungUp) => return Ok(0),
                Err(error) => return Err(io::Error::other(error)),
            };
        }
    }
}
