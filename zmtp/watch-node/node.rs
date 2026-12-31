//! What a Bitcoin node announces over ZeroMQ.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use crate::subscriber::{Counters, Lost};

const TOPICS: [&str; 2] = ["hashblock", "hashtx"];
/// A hash is far below. For whole blocks, `rawblock`, take 4 MiB: `4 << 20`.
const LARGEST_PART_BYTES: usize = 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct Announcement {
    /// `hashblock` or `hashtx`.
    pub topic: String,
    /// As explorers show it.
    pub hash: String,
    /// How many of this kind were lost just before, those that came while nobody listened included.
    pub missed: Lost,
}

/// Gives each announcement to `see`, until the node stops. Keep `counters` from one call to the next.
pub fn follow(
    address: &str,
    counters: &mut Counters,
    mut see: impl FnMut(Announcement),
) -> Result<(), Box<dyn Error>> {
    let mut node = counters.call(address, &TOPICS, LARGEST_PART_BYTES)?;
    while let Some(message) = node.next_message()? {
        let hash = message.body();
        if hash.len() != 32 {
            return Err(format!("a hash of {} bytes: this is no node", hash.len()).into());
        }
        let hash = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        see(Announcement { topic: message.topic(), hash, missed: counters.lost_before(&message) });
    }
    Ok(())
}
