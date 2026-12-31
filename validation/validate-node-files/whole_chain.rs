//! The whole chain that a node keeps on its disk, validated from the first block, with the coins in memory.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::path::Path;

use bitcoin2050_block_files::{BlockDirectory, BlockReader, IndexedBlock, NetworkMagic};
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::BlockIntegrity;
use bitcoin2050_validation::chain::{BatchLimits, ChainError, ChainTip, FeedError, InvalidBlock};
use bitcoin2050_validation::from_files::{
    BlockFilesError, ChainEnd, ChainPlan, FilesToValidate, ValidatedFiles, plan_chain,
    validate_block_files,
};
use bitcoin2050_validation::{PipelineOptions, ScriptVerifier};

use crate::branches::{
    best_without, cut_in_words, is_judged_after_writing, is_last_block_lost, is_next_block_lost,
    node_went_on_after,
};

/// What a thread takes at once: 32 MB of blocks, or a thousand of them.
const BATCH: BatchLimits = BatchLimits { target_bytes: 32 << 20, max_blocks: 1_000 };

pub struct WholeChain {
    /// The last valid block, the coins that are left, and the blocks that nothing links to the chain.
    pub validated: ValidatedFiles,
    /// The node took a block after the last one, and none of its files has it.
    pub is_next_block_lost: bool,
    /// What is wrong with a block beside the chain, that lost or was refused. Nobody needs it, and the disk is not good.
    pub damage_beside: Option<String>,
    /// Blocks that break a rule, and why. The node refused them too, kept them in its files, and followed another branch.
    pub refused: Vec<String>,
}

/// Checks every signature and every rule. The error says which block breaks which rule, or which file is damaged. What comes back is valid, and may not be
/// all that the node had: ask `trouble_of`.
pub fn validate(
    folder: &Path,
    (magic, parameters): (NetworkMagic, &'static ChainParameters),
) -> Result<WholeChain, String> {
    let directory = BlockDirectory::open(folder, magic).map_err(|error| error.to_string())?;
    if directory.file_numbers().is_empty() {
        return Err(format!("{} has no blk*.dat file", folder.display()));
    }
    let first = parameters.genesis_block_hash();
    let threads = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let mut end = ChainEnd::MostWork;
    let (mut refused, mut names) = (Vec::new(), HashSet::new());
    loop {
        let files = FilesToValidate { directory: &directory, parameters, end, batch_limits: BATCH };
        let options = PipelineOptions::with_threads(threads);
        let error = match validate_block_files(&files, &ScriptVerifier::new(), options) {
            Ok(validated) => {
                let last = validated.tip.block_hash;
                let is_next_block_lost =
                    is_next_block_lost(&last, folder, magic)? || is_last_block_lost(folder, magic)?;
                let mut damage_beside = None;
                if validated.off_chain_block_count > 0 {
                    let plan = plan_chain(&directory, first, end, threads);
                    let plan = plan.map_err(|error| error.to_string())?;
                    damage_beside = first_damaged(plan.off_chain_blocks(), &directory);
                }
                return Ok(WholeChain { validated, is_next_block_lost, damage_beside, refused });
            }
            Err(error) => error,
        };
        // A node writes a block, judges it, and never takes it out of its files. Its chain is then the best of the other branches.
        let plan = plan_chain(&directory, first, ChainEnd::MostWork, threads)
            .map_err(|error| error.to_string())?;
        let block = refused_by_the_node(&error, &directory, &plan).ok_or(error.to_string())?;
        names.insert(block.block_hash);
        refused.push(error.to_string());
        end = last_block(&best_without(&names, &plan).chain)?.into();
    }
}

/// What is there is valid, and the node had more.
pub fn trouble_of(chain: &WholeChain) -> Option<String> {
    let why = "a block before is missing, or this is damage";
    match chain.validated.unlinked_block_count {
        0 if chain.is_next_block_lost => Some(cut_in_words(chain.validated.tip.height)),
        0 => chain.damage_beside.clone(),
        1 => Some(format!("1 block follows nothing: {why}")),
        count => Some(format!("{count} blocks follow nothing: {why}")),
    }
}

/// The first of these blocks that does not hold what its header says. The proof of work is that of the header alone.
fn first_damaged(blocks: &[IndexedBlock], directory: &BlockDirectory) -> Option<String> {
    let mut reader = BlockReader::new(directory);
    blocks.iter().find_map(|block| {
        let read = reader.read_block(block).and_then(|bytes| bytes.decode());
        let why = match read.map(|block| block.integrity()) {
            // Before segwit, a few blocks spoke of witnesses that they never had.
            Ok(BlockIntegrity::Whole | BlockIntegrity::WithoutItsWitnesses) => return None,
            Ok(_) => "it is not what its header says".to_owned(),
            Err(error) => error.to_string(),
        };
        let (file, byte) = (block.location.file_number, block.location.record_offset_bytes);
        Some(format!("a block beside the chain is damaged, {file} at byte {byte}: {why}"))
    })
}

/// The block to blame, when the node refused it too: it is not damaged, and nothing after it was taken.
fn refused_by_the_node<'error>(
    error: &'error FeedError<BlockFilesError>,
    directory: &BlockDirectory,
    plan: &ChainPlan,
) -> Option<&'error InvalidBlock> {
    let FeedError::Validation(ChainError::InvalidBlock(block)) = error else { return None };
    let blocks = [plan.chain_blocks(), plan.off_chain_blocks()].concat();
    let is_refused = is_judged_after_writing(&block.error)
        && !node_went_on_after(&block.block_hash, directory, &blocks);
    is_refused.then_some(block)
}

fn last_block(chain: &[IndexedBlock]) -> Result<ChainTip, String> {
    let last = chain.last().ok_or("the first block of the network is missing")?;
    let height = u32::try_from(chain.len() - 1).map_err(|error| error.to_string())?;
    Ok(ChainTip { height, block_hash: last.block_hash })
}
