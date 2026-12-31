//! Reads a block from the files of a node, and makes sure that it is as its miner made it.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_block_files::{BlockReader, IndexedBlock};
use bitcoin2050_primitives::{BlockIntegrity, BlockView};

/// The block, once its transactions and its signatures are those that its header names. Opening the chain reads the headers alone, and a disk may change a
/// bit without a word: a sum would be false, or a text would not be found.
pub fn read_whole<'reader>(
    reader: &'reader mut BlockReader<'_>,
    height: u32,
    block: &IndexedBlock,
) -> Result<BlockView<'reader>, String> {
    let of_this_block = |error: &dyn std::fmt::Display| format!("block {height}: {error}");
    let stored = reader.read_block(block).map_err(|error| of_this_block(&error))?;
    let decoded = stored.decode().map_err(|error| of_this_block(&error))?;
    match decoded.integrity() {
        BlockIntegrity::Whole | BlockIntegrity::WithoutItsWitnesses => Ok(decoded),
        BlockIntegrity::OtherTransactions | BlockIntegrity::OtherWitnesses => {
            Err(of_this_block(&"it is damaged in the files of the node"))
        }
    }
}
