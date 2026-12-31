//! Which outputs of each block are still unspent at the end of a chain: the hints, a small file.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_consensus::Network;
use bitcoin2050_swiftsync::{CoinbaseOutputs, HintsfileGenerator, StoreAtTarget};
use bitcoin2050_utxo_store::{BlockChanges, CreationRule, UtxoStore};

/// The bytes of the file. `unspent` holds the coins after the block at `last_height`.
pub fn hints_of(
    chain: &NodeChain,
    network: Network,
    unspent: &dyn UtxoStore,
    last_height: u32,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let unspent = StoreAtTarget(unspent);
    let mut generator = HintsfileGenerator::new(last_height, &unspent);
    let mut reader = chain.reader();
    // Block 0 has no hint: its coin can never be spent.
    for (height, block) in chain.blocks().skip(1).take_while(|(height, _)| *height <= last_height) {
        let decoded = reader.read_block(block)?.decode()?;
        let changes = BlockChanges::of_block(&decoded, height, CreationRule::MustBeNew)?;
        let coinbase = CoinbaseOutputs::of_block(network, height, &block.block_hash);
        generator.add_block(height, &changes, coinbase)?;
    }
    Ok(generator.finish()?.bytes)
}
