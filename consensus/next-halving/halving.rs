//! What each block creates, and when that is cut in half.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_consensus::{BlockHeight, NetworkParameters, block_subsidy_sats};

const NETWORK: NetworkParameters = NetworkParameters::MAINNET;
const SECONDS_PER_DAY: u64 = 86_400;

#[derive(Debug, PartialEq, Eq)]
pub struct Halving {
    /// The first block that creates half as much.
    pub height: u32,
    /// How many blocks to wait for, that one included.
    pub blocks_left: u32,
    /// At ten minutes a block. The real date moves by weeks: miners come and go.
    pub days_left: u64,
}

/// When what the block after `last_height` creates is cut in half. Nothing once there is nothing left to cut.
pub fn next_halving(last_height: u32) -> Option<Halving> {
    if created_after(last_height) == 0 {
        return None;
    }
    let interval = NETWORK.subsidy_halving_interval_blocks().get();
    let next_block = last_height.checked_add(1)?;
    let height = (next_block / interval + 1).checked_mul(interval)?;
    let blocks_left = height - last_height;
    let seconds = u64::from(blocks_left) * u64::from(NETWORK.target_spacing_seconds().get());
    Some(Halving { height, blocks_left, days_left: seconds / SECONDS_PER_DAY })
}

/// What the block after `last_height` creates, in satoshis.
pub fn created_after(last_height: u32) -> u64 {
    last_height.checked_add(1).map_or(0, created_by)
}

/// What the rules allowed to create up to `last_height`, in satoshis, one whole period after the other. A few miners took less than
/// their due: a little less exists.
pub fn created_up_to(last_height: u32) -> u64 {
    let interval = NETWORK.subsidy_halving_interval_blocks().get();
    let mut satoshis = 0;
    for period in 0..=last_height / interval {
        let first = period * interval;
        let blocks = (last_height - first).min(interval - 1) + 1;
        satoshis += u64::from(blocks) * created_by(first);
    }
    satoshis
}

fn created_by(height: u32) -> u64 {
    block_subsidy_sats(BlockHeight::new(height), &NETWORK)
}
