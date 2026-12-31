//! A cache that keeps its values compressed, so that the same memory holds several times more of them.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_zstd::{
    CompressionLevel, Compressor, DecodeError, Decoder, DecoderLimits, EncoderOptions,
    LevelOutOfRange,
};

use crate::recent::Recent;

/// The longest value that the cache takes, 16 MB. None of ours is as long.
pub const MAX_VALUE_BYTES: usize = 16 << 20;

/// Give one to each thread, or put one behind a `Mutex`.
pub struct Cache {
    values: Recent<String>,
    /// Both keep their memory from one value to the next: that is most of the time of a small value.
    compressor: Compressor,
    decoder: Decoder,
}

impl Cache {
    /// Level 1: a cache is written as often as it is read.
    pub fn with_room_for(room_bytes: usize) -> Result<Self, LevelOutOfRange> {
        Ok(Self {
            values: Recent::with_room_for(room_bytes),
            compressor: Compressor::new(EncoderOptions::new(CompressionLevel::new(1)?)),
            decoder: Decoder::new(DecoderLimits::for_output(MAX_VALUE_BYTES as u64)),
        })
    }

    /// When there is no room left, the value that nobody asked for in the longest time leaves. One that is longer than the limit is not
    /// kept: `get` gives nothing, as for a value that has left.
    pub fn put(&mut self, key: &str, value: &[u8]) {
        if value.len() > MAX_VALUE_BYTES {
            self.values.remove(key); // nobody must see the old one
            return;
        }
        let mut packed = Vec::new();
        self.compressor.compress_into(value, &mut packed);
        self.values.put(key.to_owned(), key.len(), packed);
    }

    /// `None` for a value that has left, or was never there: ask your database, and `put` it back.
    pub fn get(&mut self, key: &str) -> Result<Option<Vec<u8>>, DecodeError> {
        let Some(packed) = self.values.get(key) else {
            return Ok(None);
        };
        let mut value = Vec::new();
        self.decoder.decompress_into(packed, None, &mut value)?;
        Ok(Some(value))
    }

    /// For a value that has changed in your database.
    pub fn remove(&mut self, key: &str) {
        self.values.remove(key);
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn used_bytes(&self) -> usize {
        self.values.used_bytes()
    }
}
