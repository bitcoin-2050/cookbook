//! What the files of a node hold beside its chain. A node writes a block, then judges its coins and its signatures, and never takes it out
//! again: the block with the most work may be one that it refused, and its chain is then another branch.

#![allow(dead_code, reason = "each program of this page takes what it needs")]

use std::collections::HashSet;
use std::fmt::Display;
use std::io::{ErrorKind, Read};
use std::iter;
use std::path::Path;

use bitcoin2050_block_files::{
    BlockDirectory, BlockFileNumber, IndexedBlock, NetworkMagic, UndoErrorKind, UndoReader,
    order_by_header_links,
};
use bitcoin2050_primitives::{BlockHash, Hash256};
use bitcoin2050_validation::BlockError;
use bitcoin2050_validation::from_files::ChainPlan;

/// The blocks of the files, in two.
pub struct Branches {
    /// From the first block of the network to the last one, each at the place of its height.
    pub chain: Vec<IndexedBlock>,
    /// Branches that lost, blocks that were refused, and those that nothing links to the first one.
    pub others: Vec<IndexedBlock>,
}

/// The chain with the most work that goes through none of the `refused` blocks, from the first one of the plan.
pub fn best_without(refused: &HashSet<BlockHash>, plan: &ChainPlan) -> Branches {
    let (chain, others) = (plan.chain_blocks(), plan.off_chain_blocks());
    if refused.is_empty() {
        return Branches { chain: chain.to_vec(), others: others.to_vec() };
    }
    let first = chain[0].block_hash;
    let is_refused = |block: &IndexedBlock| refused.contains(&block.block_hash);
    let (mut others, blocks): (Vec<_>, Vec<_>) =
        chain.iter().chain(others).copied().partition(is_refused);
    let order = order_by_header_links(blocks);
    others.extend(order.stale_blocks);
    let mut chain = Vec::new();
    for part in order.segments {
        if part.blocks.first().is_some_and(|block| block.block_hash == first) {
            chain = part.blocks;
        } else {
            others.extend(part.blocks); // a block before these is missing, or refused
        }
    }
    Branches { chain, others }
}

/// The blocks that follow one of `names`, at once or later, then those that do not.
pub fn those_after(
    mut names: HashSet<BlockHash>,
    blocks: &[IndexedBlock],
) -> (Vec<IndexedBlock>, Vec<IndexedBlock>) {
    let (mut after, mut left) = (Vec::new(), blocks.to_vec());
    loop {
        // The files have them in any order.
        let follows = |block: &IndexedBlock| names.contains(&block.previous_block_hash);
        let (found, others): (Vec<_>, Vec<_>) = left.into_iter().partition(follows);
        if found.is_empty() {
            return (after, others);
        }
        names.extend(found.iter().map(|block| block.block_hash));
        after.extend(found);
        left = others;
    }
}

/// Whether a node judges this before it writes a block, or after. What it judges before, none of its files breaks: the disk is damaged, or
/// the node has other rules than we have.
pub fn is_judged_after_writing(error: &BlockError) -> bool {
    match error {
        BlockError::Check(_) => false,
        BlockError::Connect(_) | BlockError::Verify(_) => true,
    }
}

/// How many of the blocks after a refused one are looked for in the files `rev*.dat`: a node that took them has the first one there.
const BLOCKS_LOOKED_FOR: usize = 10;

/// Whether the node went on after this block. Once it has taken a block, it writes the coins that this one spent in its files `rev*.dat`: they
/// are there for one of the next blocks. Without these files, nobody can tell, and it did.
pub fn node_went_on_after(
    name: &BlockHash,
    directory: &BlockDirectory,
    blocks: &[IndexedBlock],
) -> bool {
    let mut records = UndoReader::new(directory);
    let (after, _) = those_after(HashSet::from([*name]), blocks);
    after.iter().take(BLOCKS_LOOKED_FOR).any(|later| match records.read_undo(later) {
        Err(error) => !matches!(error.kind, UndoErrorKind::NoRecord),
        Ok(_) => true,
    })
}

/// Whether a node took a block after this one, and none of its files has it: their end was cut, just between two blocks, and nothing else shows it.
/// The files `rev*.dat` tell, since they have the coins that each block spent. Without them, nobody can.
pub fn is_next_block_lost(
    name: &BlockHash,
    folder: &Path,
    magic: NetworkMagic,
) -> Result<bool, String> {
    let open = || BlockDirectory::open(folder, magic).map_err(|error| error.to_string());
    if !has_coins_of_the_next(name, &open()?)? {
        return Ok(false);
    }
    // A node that is running may have written it since somebody looked: the block comes first, and its coins next.
    let files = open()?.scan_all_files();
    let mut blocks = files.iter().flat_map(|file| &file.scan.blocks);
    Ok(!blocks.any(|block| block.previous_block_hash == *name))
}

/// Whether the last block that a node took is in none of its files. [`is_next_block_lost`] looks after one block, the last of a chain. When two blocks came
/// at the same height, and the files were cut right after them, that chain may end with the one that lost: the coins follow the other.
pub fn is_last_block_lost(folder: &Path, magic: NetworkMagic) -> Result<bool, String> {
    let open = || BlockDirectory::open(folder, magic).map_err(|error| error.to_string());
    let directory = open()?;
    for number in last_files(&directory) {
        let records = undo_records(number, &directory)?;
        let Some(last) = coins_in(&records, magic).last() else { continue };
        // As above: the block comes first, and its coins next.
        let directory = open()?;
        let is_there = directory.file_numbers().contains(&number);
        let blocks = if is_there { directory.scan_one_file(number).blocks } else { Vec::new() };
        if !blocks.iter().any(|block| last.follow(&block.previous_block_hash)) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn has_coins_of_the_next(name: &BlockHash, directory: &BlockDirectory) -> Result<bool, String> {
    for number in last_files(directory) {
        let records = undo_records(number, directory)?;
        if coins_in(&records, directory.magic()).any(|coins| coins.follow(name)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The coins of a block are in the file of the same number as the block: the last one, or the next one when a whole file is lost.
fn last_files(directory: &BlockDirectory) -> Vec<BlockFileNumber> {
    let last = directory.file_numbers().last();
    last.map_or(Vec::new(), |last| vec![*last, BlockFileNumber(last.0.saturating_add(1))])
}

/// What a file `rev*.dat` holds, in clear. Nothing when it is not there.
fn undo_records(number: BlockFileNumber, directory: &BlockDirectory) -> Result<Vec<u8>, String> {
    let mut records = Vec::new();
    let read = directory.open_undo_file(number).and_then(|mut file| file.read_to_end(&mut records));
    match read {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(format!("{}: {error}", number.undo_file_name()))
        }
        _ => {
            directory.key().apply(&mut records, 0);
            Ok(records)
        }
    }
}

/// The coins that one block spent.
struct SpentCoins<'record> {
    coins: &'record [u8],
    checksum: &'record [u8; 32],
}

impl SpentCoins<'_> {
    /// Whether they are those of a block that follows this one.
    fn follow(&self, name: &BlockHash) -> bool {
        let covered = [name.as_hash().as_bytes(), self.coins].concat();
        Hash256::double_sha256(&covered).as_bytes() == self.checksum
    }
}

/// Each record has the mark of the network, the size of the coins, the coins, and a checksum of 32 bytes: that of the name of the block before, then of
/// the coins. After the last one, a node leaves zeros.
fn coins_in(mut records: &[u8], magic: NetworkMagic) -> impl Iterator<Item = SpentCoins<'_>> {
    iter::from_fn(move || {
        let (size, rest) = records.strip_prefix(magic.as_bytes())?.split_first_chunk()?;
        let size = usize::try_from(u32::from_le_bytes(*size)).ok()?;
        let (coins, rest) = rest.split_at_checked(size)?;
        let (checksum, rest) = rest.split_first_chunk()?;
        records = rest;
        Some(SpentCoins { coins, checksum })
    })
}

/// What to say of [`is_next_block_lost`]. `height` is that of the last block of the files.
pub fn cut_in_words(height: impl Display) -> String {
    format!(
        "the files end at block {height}, and the node had taken one more: their end is lost, or they were copied while the node was running"
    )
}
