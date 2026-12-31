//! What each level gives with your own data, on this computer.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::time::Instant;

use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

/// From the fastest to the smallest. Those between two of them are between them in speed.
pub const LEVELS: [i32; 9] = [-5, 1, 3, 6, 9, 12, 13, 16, 19];
/// Of each, the best of three times: the others were disturbed by something else.
const ROUNDS: u32 = 3;

pub struct Measure {
    pub level: i32,
    pub packed_bytes: usize,
    pub compress_mb_per_second: f64,
    pub open_mb_per_second: f64,
}

pub fn measure(content: &[u8], level: i32) -> Result<Measure, Box<dyn Error>> {
    let options = EncoderOptions::new(CompressionLevel::new(level)?);
    let limits = DecoderLimits::for_output(u64::try_from(content.len())?);
    let mut packed = Vec::new();
    let (mut compress_seconds, mut open_seconds) = (f64::MAX, f64::MAX);
    for _ in 0..ROUNDS {
        let start = Instant::now();
        packed = compress(content, &options);
        compress_seconds = compress_seconds.min(start.elapsed().as_secs_f64());

        let start = Instant::now();
        let opened = decompress(&packed, &limits, None)?;
        open_seconds = open_seconds.min(start.elapsed().as_secs_f64());
        if opened != content {
            return Err(format!("level {level} gave another content").into());
        }
    }
    let megabytes = content.len() as f64 / 1e6;
    Ok(Measure {
        level,
        packed_bytes: packed.len(),
        compress_mb_per_second: megabytes / compress_seconds,
        open_mb_per_second: megabytes / open_seconds,
    })
}

/// The one that makes the smallest file among those that write that many megabytes a second, or more.
pub fn smallest_as_fast_as(measures: &[Measure], mb_per_second: f64) -> Option<&Measure> {
    let fast_enough = |measure: &&Measure| measure.compress_mb_per_second >= mb_per_second;
    measures.iter().filter(fast_enough).min_by_key(|measure| measure.packed_bytes)
}
