//! Goes through the whole chain, one block after the other.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::Write;

use bitcoin2050_block_files::NodeChain;

use crate::whole_block::read_whole;

/// Writes one line for each block, in the order of the chain, then the blocks that lost.
pub fn list(chain: &NodeChain, output: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let mut reader = chain.reader();
    for (height, block) in chain.blocks() {
        // One block in memory at a time: this place is used again for the next one.
        let whole = read_whole(&mut reader, height, block)?;

        // Your work goes here: `whole` has the header, the transactions, their inputs and their outputs.
        let (hash, bytes) = (block.block_hash, block.location.block_size_bytes);
        let transactions = match whole.transactions.len() {
            1 => "1 transaction".to_owned(),
            count => format!("{count} transactions"),
        };
        writeln!(output, "{height} {hash} {bytes} bytes, {transactions}")?;
    }
    for block in chain.stale_blocks() {
        writeln!(output, "lost: {}", block.block_hash)?;
    }
    Ok(())
}
