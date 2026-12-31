//! Where every coin of a chain goes, checked on all the threads, in any order, without a list of coins.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::iter::Rev;
use std::ops::RangeInclusive;
use std::sync::Mutex;

use bitcoin2050_block_files::{NodeChain, UndoReader};
use bitcoin2050_consensus::{ChainParameters, Network};
use bitcoin2050_primitives::{BlockIntegrity, BlockView};
use bitcoin2050_swiftsync::{
    Aggregates, CoinHasher, CoinbaseEntry, CoinbaseOutputs, HintedBlock, Hintsfile, Salt,
    apply_hints, decode_block_undo, first_repeated_coinbase,
};
use bitcoin2050_utxo_store::{BlockChanges, CreationRule};

/// An error that a thread can give back.
type Failure = Box<dyn Error + Send + Sync>;

/// The coins that nobody has spent at the end.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Unspent {
    /// The last block that the hints speak of. Those after it were not looked at.
    pub up_to: u32,
    pub count: usize,
    pub amount_sats: u64,
}

/// What some of the blocks say, in any order.
#[derive(Default)]
struct Part {
    sums: Aggregates,
    coinbases: Vec<CoinbaseEntry>,
    unspent: Unspent,
}

/// The coins unspent at the height of the hints. An error when a hint, a coin or the chain is wrong: the usual way, block after
/// block, then says which.
pub fn check(
    chain: &NodeChain,
    parameters: &ChainParameters,
    hints: &[u8],
    threads: usize,
) -> Result<Unspent, Failure> {
    let hints = Hintsfile::parse(hints)?;
    check_first_block(chain, parameters)?;
    // A new secret each time: without it, someone could prepare lies that cancel out.
    let hasher = CoinHasher::new(&Salt::from_operating_system()?);
    // The heights left to take, from the last one down.
    let left = Mutex::new((1..=hints.target_height()).rev());
    let work = || check_part(chain, parameters, &hints, &hasher, &left);
    let parts: Vec<Result<Part, Failure>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let stopped = |_| Err("a thread stopped".into());
        workers.into_iter().map(|worker| worker.join().unwrap_or_else(stopped)).collect()
    });

    let mut all = Part::default();
    for part in parts {
        let part = part?;
        all.sums = all.sums.combined_with(part.sums);
        all.coinbases.extend(part.coinbases);
        all.unspent.count += part.unspent.count;
        all.unspent.amount_sats += part.unspent.amount_sats;
    }
    if first_repeated_coinbase(&mut all.coinbases).is_some() || !all.sums.are_equal() {
        return Err("a hint, a coin or the chain is wrong".into());
    }
    Ok(Unspent { up_to: hints.target_height(), ..all.unspent })
}

/// The work of one thread: it takes blocks until none is left.
fn check_part(
    chain: &NodeChain,
    parameters: &ChainParameters,
    hints: &Hintsfile<'_>,
    hasher: &CoinHasher,
    left: &Mutex<Rev<RangeInclusive<u32>>>,
) -> Result<Part, Failure> {
    let (mut blocks, mut undos) = (chain.reader(), UndoReader::new(chain.directory()));
    let network: Network = parameters.network();
    let mut part = Part::default();
    let next = || left.lock().ok()?.next();
    while let Some(height) = next() {
        let block = chain.block_at(height).ok_or("the hints go past the chain")?;
        let decoded = blocks.read_block(block)?.decode()?;
        check_integrity(&decoded, height, parameters)?;
        let outcome = apply_hints(
            &HintedBlock {
                height,
                changes: &BlockChanges::of_block(&decoded, height, CreationRule::MustBeNew)?,
                spent_coins: &decode_block_undo(undos.read_undo(block)?.bytes)?,
                hints: &hints.block_unspent_indices(height)?,
                coinbase_outputs: CoinbaseOutputs::of_block(network, height, &block.block_hash),
            },
            hasher,
        )?;
        // In a node of yours, check the rest of the block here: `outcome.spent` has its coins.
        part.sums = part.sums.combined_with(outcome.aggregates);
        part.coinbases.extend(outcome.coinbase);
        part.unspent.count += outcome.survivors.len();
        part.unspent.amount_sats +=
            outcome.survivors.iter().map(|creation| creation.coin.amount_sats).sum::<u64>();
    }
    Ok(part)
}

/// The first block has no coin to follow, and says which network this is.
fn check_first_block(chain: &NodeChain, parameters: &ChainParameters) -> Result<(), Failure> {
    let first = chain.block_at(0).ok_or("the chain has no block")?;
    if first.block_hash != parameters.genesis_block_hash() {
        return Err(
            format!("block 0: {} is not the first of this network", first.block_hash).into()
        );
    }
    check_integrity(&chain.reader().read_block(first)?.decode()?, 0, parameters)
}

/// Without this, somebody could change who is paid, or a signature, and the sums would still be equal.
pub fn check_integrity(
    block: &BlockView<'_>,
    height: u32,
    parameters: &ChainParameters,
) -> Result<(), Failure> {
    let segwit_height = parameters.consensus().segwit_height().value();
    let wrong = match block.integrity() {
        BlockIntegrity::Whole => return Ok(()),
        // A few miners wrote such blocks before the rule began, and they are right.
        BlockIntegrity::WithoutItsWitnesses if height < segwit_height => return Ok(()),
        BlockIntegrity::WithoutItsWitnesses => "its signatures were taken out",
        BlockIntegrity::OtherTransactions => "its transactions are not those of its header",
        BlockIntegrity::OtherWitnesses => "its signatures are not those that it commits to",
    };
    Err(format!("block {height}: {wrong}").into())
}
