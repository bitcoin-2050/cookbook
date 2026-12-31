//! How long each block takes when miners leave, or come, until the difficulty has followed.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ops::RangeInclusive;
use std::time::Duration;

use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, HeaderContext, NetworkParameters, UnixTimeSeconds, derive_target,
    expected_bits,
};
use bitcoin2050_primitives::ChainWork;

const NETWORK: NetworkParameters = NetworkParameters::MAINNET;
/// Past these, the simulation says nothing useful: nobody mines, or everybody does.
const PERCENTAGES: RangeInclusive<f64> = 1.0..=10_000.0;
/// Blocks as slow or as fast as usual, to one part in a hundred: the difficulty has followed.
const CLOSE_ENOUGH: f64 = 0.01;
const DAY: f64 = 86_400.0;

/// The 2,016 blocks between two changes of the difficulty.
#[derive(Debug, PartialEq)]
pub struct Period {
    pub first_height: u32,
    /// The difficulty, as headers write it.
    pub bits: u32,
    pub seconds_per_block: f64,
}

impl Period {
    pub fn days(&self) -> f64 {
        self.seconds_per_block * f64::from(blocks_per_period()) / DAY
    }

    /// Whether blocks come every ten minutes again.
    pub fn is_as_usual(&self) -> bool {
        (self.seconds_per_block / usual_seconds() - 1.0).abs() < CLOSE_ENOUGH
    }
}

/// The miners were as many as the difficulty `bits` asks for, and `percentage` of them stay. They leave at the first block
/// of a period: the worst moment, since the difficulty stays the same for all of it. The last period is the one where nothing changes any more.
pub fn simulate(bits: u32, percentage: f64) -> Result<Vec<Period>, Box<dyn Error>> {
    if !PERCENTAGES.contains(&percentage) {
        return Err("give a percentage from 1 to 10000".into());
    }
    derive_target(bits, &NETWORK).map_err(|rule| rule.explanation())?;
    let hashes_per_second = hashes_of(bits) / usual_seconds() * percentage / 100.0;

    let mut chain = vec![AncestorHeader { time: 0, bits }];
    let mut elapsed = Duration::ZERO;
    let mut periods: Vec<Period> = Vec::new();
    let mut bits = bits;
    loop {
        let first_height = periods.len() as u32 * blocks_per_period();
        let seconds_per_block = hashes_of(bits) / hashes_per_second;
        let period = Period { first_height, bits, seconds_per_block };
        // The difficulty has a least value, that of the first block: it follows no further.
        let is_at_the_end = periods.last().is_some_and(|last| last.bits == bits);
        let is_over = period.is_as_usual() || is_at_the_end;
        if !is_at_the_end {
            periods.push(period);
        }
        if is_over {
            return Ok(periods);
        }
        while chain.len() < periods.len() * blocks_per_period() as usize {
            elapsed += Duration::from_secs_f64(seconds_per_block);
            chain.push(AncestorHeader { time: elapsed.as_secs().try_into()?, bits });
        }
        bits = next_bits(&chain)?;
    }
}

/// The rule of the network itself, on the times that the simulation wrote.
fn next_bits(chain: &[AncestorHeader]) -> Result<u32, Box<dyn Error>> {
    let last = chain.last().ok_or("no block")?;
    let context = HeaderContext {
        network: &NETWORK,
        parent_height: BlockHeight::new(u32::try_from(chain.len())? - 1),
        ancestry: chain,
        current_time: UnixTimeSeconds::new(last.time.into()),
    };
    Ok(expected_bits(last.time, &context)?)
}

fn hashes_of(bits: u32) -> f64 {
    ChainWork::of_target(bits).hashes() as f64
}

fn blocks_per_period() -> u32 {
    NETWORK.difficulty_adjustment_interval_blocks().get()
}

fn usual_seconds() -> f64 {
    f64::from(NETWORK.target_spacing_seconds().get())
}
