//! Finds the blocks that hold some transactions, without any index.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashSet;
use std::error::Error;

use bitcoin2050_block_files::{BlockHash, NodeChain, Txid};

use crate::whole_block::read_whole;

/// Where a transaction is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub txid: Txid,
    pub height: u32,
    pub block_hash: BlockHash,
    /// 0 is the one that pays the miner.
    pub position: usize,
    /// When the miner says that it made the block, in seconds since 1970.
    pub time: u32,
}

/// Reads the chain from its last block back, and calls `found` for each transaction as soon as its block is there. It stops
/// once it has them all, and gives those that no block holds.
pub fn find(
    chain: &NodeChain,
    mut wanted: HashSet<Txid>,
    mut found: impl FnMut(Place) -> Result<(), Box<dyn Error>>,
) -> Result<HashSet<Txid>, Box<dyn Error>> {
    let mut reader = chain.reader();
    for (height, block) in chain.blocks().rev() {
        if wanted.is_empty() {
            break;
        }
        // A transaction that the disk has damaged has another name, and would not be found.
        let whole = read_whole(&mut reader, height, block)?;
        for (position, transaction) in whole.transaction_identifiers().iter().enumerate() {
            // Two blocks of 2010 hold a transaction that an older one has too: the last one counts.
            if wanted.remove(&transaction.txid) {
                let (block_hash, time) = (block.block_hash, whole.header.time);
                found(Place { txid: transaction.txid, height, block_hash, position, time })?;
            }
        }
    }
    Ok(wanted)
}
