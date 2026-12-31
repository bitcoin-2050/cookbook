//! Checks a chain with coins that somebody lends. Nobody is believed: neither who lends, nor who made the hints.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::BlockIntegrity;
use bitcoin2050_swiftsync::{
    Aggregates, CoinHasher, CoinbaseEntry, CoinbaseOutputs, Cutoff, GetSpentCoins, HintedBlock,
    Hintsfile, Salt, SpentCoinsMessage, apply_hints, first_repeated_coinbase,
};
use bitcoin2050_utxo_store::{BlockChanges, CreationRule};

#[derive(Debug, PartialEq, Eq)]
pub struct Checked {
    pub blocks: u32,
    pub unspent: usize,
}

/// Asks `borrow` for the coins that each block spends. A false one makes the sums differ at the end, and so does a false hint.
pub fn check(
    chain: &NodeChain,
    parameters: &ChainParameters,
    hints: &[u8],
    mut borrow: impl FnMut(&GetSpentCoins) -> Result<SpentCoinsMessage, Box<dyn Error>>,
) -> Result<Checked, Box<dyn Error>> {
    let hints = Hintsfile::parse(hints)?;
    let hasher = CoinHasher::new(&Salt::from_operating_system()?);
    let mut reader = chain.reader();
    let first = chain.block_at(0).ok_or("the chain has no block")?;
    let is_whole = reader.read_block(first)?.decode()?.integrity() == BlockIntegrity::Whole;
    if first.block_hash != parameters.genesis_block_hash() || !is_whole {
        return Err("block 0: it is not the first block of this network".into());
    }
    let mut sums = Aggregates::ZERO;
    let (mut coinbases, mut unspent): (Vec<CoinbaseEntry>, usize) = (Vec::new(), 0);
    for height in 1..=hints.target_height() {
        let block = chain.block_at(height).ok_or("the hints go past the chain")?;
        let decoded = reader.read_block(block)?.decode()?;
        match decoded.integrity() {
            // Without its signatures, a block still says where its coins go.
            BlockIntegrity::Whole | BlockIntegrity::WithoutItsWitnesses => {}
            _ => return Err(format!("block {height}: it does not hold what it says").into()),
        }
        let request = GetSpentCoins { block_hash: block.block_hash, cutoff: Cutoff::AllCoins };
        // The coins of another block are refused here, and those of the right one put in the order of its transactions.
        let lent = borrow(&request)?.into_undo_of(&decoded);
        let lent =
            lent.ok_or_else(|| format!("block {height}: the coins lent are not those it spends"))?;
        let coinbase = CoinbaseOutputs::of_block(parameters.network(), height, &block.block_hash);
        let outcome = apply_hints(
            &HintedBlock {
                height,
                changes: &BlockChanges::of_block(&decoded, height, CreationRule::MustBeNew)?,
                spent_coins: &lent,
                hints: &hints.block_unspent_indices(height)?,
                coinbase_outputs: coinbase,
            },
            &hasher,
        )?;
        sums = sums.combined_with(outcome.aggregates);
        coinbases.extend(outcome.coinbase);
        unspent += outcome.survivors.len();
    }
    if first_repeated_coinbase(&mut coinbases).is_some() || !sums.are_equal() {
        return Err("a coin lent, a hint or the chain is wrong".into());
    }
    Ok(Checked { blocks: hints.target_height(), unspent })
}
