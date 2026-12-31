//! When a payment that was signed ahead of time can leave.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, HeaderContext, LOCKTIME_THRESHOLD, NetworkParameters,
    SEQUENCE_FINAL, UnixTimeSeconds, is_final_lock_time, median_time_past,
};
use bitcoin2050_primitives::{Transaction, TransactionInput};

use crate::checked_chain::CheckedChain;

/// How an input asks for time since its coin arrived (BIP68): nothing with the first bit, seconds by 512 with the second.
pub const NO_WAIT: u32 = 1 << 31;
pub const WAIT_IN_TIME: u32 = 1 << 22;
const WAIT_MASK: u32 = 0xffff;
const WAIT_UNIT_SECONDS: u32 = 512;

/// What the network reads to know whether the day has come: never the clock of anybody.
#[derive(Clone, Copy)]
pub struct Clock {
    pub next_height: BlockHeight,
    /// The middle one of the last eleven times, about an hour late (BIP113).
    pub median_time: UnixTimeSeconds,
}

impl Clock {
    pub fn of_chain(chain: &CheckedChain) -> Result<Self, String> {
        Self::after_block(chain, chain.height())
    }

    /// What it was when the block of this height was the last one.
    fn after_block(chain: &CheckedChain, height: usize) -> Result<Self, String> {
        let ancestry: Vec<AncestorHeader> =
            chain.headers.iter().take(height + 1).map(AncestorHeader::from).collect();
        let last_height = u32::try_from(height).map_err(|error| error.to_string())?;
        let last_height = BlockHeight::new(last_height);
        let context = HeaderContext {
            network: &NetworkParameters::MAINNET, // the same rule on every network
            parent_height: last_height,
            ancestry: &ancestry,
            current_time: UnixTimeSeconds::new(0),
        };
        let median_time = median_time_past(&context).map_err(|error| error.to_string())?;
        Ok(Self {
            next_height: last_height.next().ok_or("this chain is too long")?,
            median_time: UnixTimeSeconds::new(median_time.into()),
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Departure {
    Now,
    /// It has a date, and no input asks for it: the network does not look at it.
    NowWhateverItsDate,
    InBlock {
        height: u32,
        blocks_to_wait: u32,
    },
    /// Counted on the clock of the blocks.
    InSeconds(i64),
}

pub fn departure_of(transaction: &Transaction, clock: Clock) -> Departure {
    let lock_time = transaction.lock_time;
    let sequences = || transaction.inputs.iter().map(|input| input.sequence);
    // The mistake that loses the date: a wallet that writes the last sequence, ffffffff, in every input.
    if lock_time != 0 && sequences().all(|sequence| sequence == SEQUENCE_FINAL) {
        return Departure::NowWhateverItsDate;
    }
    if is_final_lock_time(lock_time, sequences(), clock.next_height, clock.median_time) {
        return Departure::Now;
    }
    // The same field holds a height or a time in seconds: the small numbers are heights.
    if lock_time < LOCKTIME_THRESHOLD {
        let height = lock_time + 1;
        let blocks_to_wait = height.saturating_sub(clock.next_height.value());
        return Departure::InBlock { height, blocks_to_wait };
    }
    Departure::InSeconds(i64::from(lock_time) + 1 - clock.median_time.seconds())
}

/// When an input finds its coin old enough. `coin_height` is that of the block where the coin came.
pub fn departure_at_age(
    age: &Age,
    coin_height: u32,
    chain: &CheckedChain,
) -> Result<Departure, String> {
    let now = Clock::of_chain(chain)?;
    if coin_height == 0 || coin_height >= now.next_height.value() {
        return Err(format!("this chain has no block {coin_height} where a coin came"));
    }
    match age {
        Age::Blocks(blocks) => {
            let height = coin_height + blocks;
            let blocks_to_wait = height.saturating_sub(now.next_height.value());
            let is_time = blocks_to_wait == 0;
            Ok(if is_time { Departure::Now } else { Departure::InBlock { height, blocks_to_wait } })
        }
        Age::Seconds(seconds) => {
            // The age counts from the clock before the block of the coin.
            let before = usize::try_from(coin_height - 1).map_err(|error| error.to_string())?;
            let start = Clock::after_block(chain, before)?.median_time;
            let left = start.seconds() + i64::from(*seconds) - now.median_time.seconds();
            Ok(if left <= 0 { Departure::Now } else { Departure::InSeconds(left) })
        }
    }
}

/// The age that an input wants for the coin that it spends, beside the date of the transaction.
#[derive(Debug, PartialEq, Eq)]
pub enum Age {
    Blocks(u32),
    Seconds(u32),
}

pub fn age_wanted_by(transaction: &Transaction, input: &TransactionInput) -> Option<Age> {
    let wait = input.sequence & WAIT_MASK;
    if transaction.version.cast_unsigned() < 2 || input.sequence & NO_WAIT != 0 || wait == 0 {
        return None;
    }
    if input.sequence & WAIT_IN_TIME == 0 {
        return Some(Age::Blocks(wait));
    }
    Some(Age::Seconds(wait * WAIT_UNIT_SECONDS))
}
