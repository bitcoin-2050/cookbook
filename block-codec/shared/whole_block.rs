//! Whether these bytes are a whole block, to the last signature.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_primitives::{BlockHash, BlockIntegrity, BlockView};

/// The hash of a block is that of its first 80 bytes: the right hash says nothing yet of what follows them.
pub fn hash_of_whole(block: &[u8]) -> Result<BlockHash, Box<dyn Error>> {
    let block = BlockView::decode_exact(block)?;
    match block.integrity() {
        // The second: a few blocks from before segwit, which announce signatures and never had them.
        BlockIntegrity::Whole | BlockIntegrity::WithoutItsWitnesses => {
            Ok(block.header.block_hash())
        }
        BlockIntegrity::OtherTransactions => Err("a transaction of this block is damaged".into()),
        BlockIntegrity::OtherWitnesses => Err("a signature of this block is damaged".into()),
    }
}
