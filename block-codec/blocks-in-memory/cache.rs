//! The blocks that are asked for again and again, held in memory a third smaller.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_block_codec::{
    BlockCompression, BlockLayout, CompressionLevel, RecordError, read_stored_block, store_block,
};
use bitcoin2050_primitives::BlockHash;

use crate::recent::Recent;

const HASH_BYTES: usize = 32;

/// One for each thread, or one behind a `Mutex`.
pub struct BlockCache {
    /// Packed, each with its checksum.
    pub records: Recent<BlockHash>,
}

impl BlockCache {
    pub fn with_room_for(room_bytes: usize) -> Self {
        Self { records: Recent::with_room_for(room_bytes) }
    }

    /// When there is no room left, the block that nobody asked for in the longest time leaves.
    pub fn put(&mut self, hash: BlockHash, block: &[u8]) -> Result<(), RecordError> {
        let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
        let record = store_block(block, BlockLayout::PackedWhenSmaller, compression)?.record;
        self.records.put(hash, HASH_BYTES, record);
        Ok(())
    }

    /// The block, or `None` when it has left or was never there: fetch it then, and put it back.
    pub fn get(&mut self, hash: &BlockHash) -> Option<Vec<u8>> {
        let block = read_stored_block(self.records.get(hash)?);
        if block.is_err() {
            self.records.remove(hash); // the memory of the machine has failed: another copy will do
        }
        block.ok()
    }
}
