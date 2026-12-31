//! Keeps the unspent coins of a chain in a folder, from the files of a node, and brings them up to date.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_block_files::{BlockReader, IndexedBlock, NodeChain, UndoReader};
use bitcoin2050_primitives::{BlockHash, Hash256};
use bitcoin2050_utxo_store::{
    BlockChanges, BlockTag, Coin, CreationRule, DamagedJournal, EngineError, PageStore,
    PageStoreOptions, RecoveryReport, SpentCoins,
};

/// After a power cut, at most this many blocks are applied again.
const BLOCKS_BETWEEN_FLUSHES: u32 = 1_000;
/// One program at a time has the folder: the next one waits that long for its turn.
const PATIENCE: Duration = Duration::from_secs(5);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(5);

/// What `follow` tells while it works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The coins are those after this block.
    At { height: u32 },
    /// This block is no longer on the chain: it was undone.
    WentBack { height: u32, block_hash: BlockHash },
}

/// Brings the coins of `folder` to the last block of the chain, from wherever they stand. The first time, it makes the folder.
pub fn follow(
    chain: &NodeChain,
    folder: &Path,
    mut tell: impl FnMut(Step),
) -> Result<PageStore, Box<dyn Error>> {
    let mut store = open(chain, folder)?;
    go_back_to(chain, &mut store, &mut tell)?;

    let next_height = store.last_commit().tag.height + 1;
    // One for them all: some computers look at a file each time that it is opened, a millisecond for each block.
    let mut reader = chain.reader();
    for (height, block) in chain.blocks().filter(|(height, _)| *height >= next_height) {
        let changes = changes_of(&mut reader, block, height)?;
        store.apply_block_at(&changes, BlockTag::of_block(height, &block.block_hash))?;
        if height % BLOCKS_BETWEEN_FLUSHES == 0 {
            store.flush()?;
            tell(Step::At { height });
        }
    }
    store.flush()?;
    Ok(store)
}

fn open(chain: &NodeChain, folder: &Path) -> Result<PageStore, Box<dyn Error>> {
    let first = chain.block_at(0).ok_or("the chain has no block")?;
    // The coin of the first block can never be spent: the store starts empty, after it.
    let start = BlockTag::of_block(0, &first.block_hash);
    // When a disk loses a part of the folder, the store goes back before the damage: the node has the blocks after it.
    let options =
        || PageStoreOptions { damaged_journal: DamagedJournal::GoBack, ..Default::default() };
    let opened = open_in_turn(|| PageStore::open_or_create(folder, start, options()));
    let store = opened.map_err(|error| match error {
        EngineError::DirectoryLocked { .. } => "another program has this folder open".to_owned(),
        EngineError::DirectoryNotEmpty { .. } => {
            "there are files here, and not all those of the coins: give a new folder, or remove this one".to_owned()
        }
        // A full disk, a right that is missing: the files are whole.
        error if !error.is_damage() => error.to_string(),
        damage => format!(
            "a file is damaged or missing ({damage}): remove this folder, and run again to make it from the first block"
        ),
    })?;
    Ok(store)
}

/// Opens the coins as soon as the program that has them lets them go.
fn open_in_turn(
    open: impl Fn() -> Result<(PageStore, RecoveryReport), EngineError>,
) -> Result<PageStore, EngineError> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match open() {
            Err(EngineError::DirectoryLocked { .. }) if Instant::now() < deadline => {
                thread::sleep(TIME_BETWEEN_TRIES);
            }
            opened => return opened.map(|(store, _)| store),
        }
    }
}

/// What a block spends and creates.
pub fn changes_of(
    reader: &mut BlockReader<'_>,
    block: &IndexedBlock,
    height: u32,
) -> Result<BlockChanges, Box<dyn Error>> {
    // Two old blocks of the main network repeat a coinbase, and replace its coin.
    let coinbase_rule = match height {
        91_842 | 91_880 => CreationRule::MayReplaceExisting,
        _ => CreationRule::MustBeNew,
    };
    let block = reader.read_block(block)?.decode()?;
    Ok(BlockChanges::of_block(&block, height, coinbase_rule)?)
}

/// Undoes the blocks of the store that are no longer on the chain, from the last one.
fn go_back_to(
    chain: &NodeChain,
    store: &mut PageStore,
    tell: &mut impl FnMut(Step),
) -> Result<(), Box<dyn Error>> {
    let mut undos = UndoReader::new(chain.directory());
    loop {
        let BlockTag { height, block_hash } = store.last_commit().tag;
        let block_hash = BlockHash::from_hash(Hash256::from_bytes(block_hash));
        if chain.block_at(height).is_some_and(|block| block.block_hash == block_hash) {
            return Ok(());
        }
        let mut lost_blocks = chain.stale_blocks().iter();
        let lost = lost_blocks.find(|block| block.block_hash == block_hash);
        let lost = lost.ok_or("the coins are those of another chain")?;

        let changes = changes_of(&mut chain.reader(), lost, height)?;
        // The store does not keep what a block spent: the node does, in its files `rev*.dat`.
        let coins = undos.read_undo(lost)?.decode()?;
        let coins = coins.into_iter().flatten().map(|coin| Coin {
            height: coin.height,
            is_coinbase: coin.is_coinbase,
            amount_sats: coin.amount_sats,
            script_pubkey: coin.script_pubkey.into(),
        });
        let outpoints = changes.transactions.iter().flat_map(|each| each.spent.iter().copied());
        let spent = SpentCoins { spent: outpoints.zip(coins).collect(), replaced: Vec::new() };
        let before = BlockTag::of_block(height - 1, &lost.previous_block_hash);
        store.undo_block_at(&changes, &spent, BlockTag::of_block(height, &block_hash), before)?;
        tell(Step::WentBack { height, block_hash });
    }
}
