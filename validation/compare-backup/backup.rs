//! Whether the backup of a node is good: every block of it whole and valid, and on the chain of the node, but for the last ones that the
//! network may have replaced since.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashSet;
use std::error::Error;
use std::num::NonZeroUsize;
use std::path::Path;
use std::thread;

use bitcoin2050_block_files::{BlockDirectory, BlockHash, IndexedBlock, NetworkMagic};
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_validation::from_files::{ChainEnd, ChainPlan, plan_chain};

use crate::branches::{best_without, is_next_block_lost};
use crate::ledger::{Ledger, Step};
use crate::old_blocks::damaged_block;

/// The network replaces its last block now and then, and rarely more: a node goes back by itself. Beyond this, the backup is that of another
/// chain.
const MOST_BLOCKS_REPLACED: usize = 6;
/// Those that a node takes in an hour: its files `rev*.dat` are copied after the blocks.
const MOST_BLOCKS_LATE: usize = 6;

#[derive(Debug, PartialEq, Eq)]
pub struct Comparison {
    pub backup_height: usize,
    pub node_height: usize,
    /// The last block that both have.
    pub last_shared: usize,
    /// What is wrong with a block, or with the files. Nothing when the backup is good.
    pub fault: Option<String>,
}

impl Comparison {
    /// Good when a node could start again from it, with how old it is; or bad, and why.
    pub fn verdict(&self) -> Result<String, String> {
        if let Some(fault) = &self.fault {
            return Err(fault.clone());
        }
        let Self { backup_height, node_height, last_shared, .. } = self;
        if last_shared == backup_height {
            return Ok(format!("{} behind the node", in_blocks(node_height - backup_height)));
        }
        if last_shared == node_height {
            return Ok(format!("{} ahead of the node", in_blocks(backup_height - node_height)));
        }
        let replaced = backup_height - last_shared;
        if replaced > MOST_BLOCKS_REPLACED {
            return Err(format!(
                "after block {last_shared}, it is not the chain of the node: its last {replaced} blocks are others"
            ));
        }
        let which = if replaced == 1 { "block".to_owned() } else { in_blocks(replaced) };
        let behind = in_blocks(node_height - last_shared);
        Ok(format!("{behind} behind the node, that replaced the last {which} of the backup since"))
    }
}

fn in_blocks(count: usize) -> String {
    if count == 1 { "1 block".to_owned() } else { format!("{count} blocks") }
}

/// Reads every block of the backup. The new ones are validated, every signature included; those of the last time, that were valid,
/// are compared with what their headers say. `own` is a folder for this program, one for each backup.
pub fn compare(
    node: &Path,
    backup: &Path,
    network: (NetworkMagic, &'static ChainParameters),
    own: &Path,
) -> Result<Comparison, Box<dyn Error>> {
    let node_plan = plan_of(node, network)?;
    let in_backup = |error: Box<dyn Error>| format!("{}: {error}", backup.display());
    let mut ledger = Ledger::open(backup, network, own)?;
    let step = ledger.catch_up(0, &mut |_| Ok(())).map_err(in_backup)?;
    // A block that breaks a rule, and that the node refused, is no part of either chain.
    let followed = best_without(ledger.refused(), &node_plan).chain;
    if step.damage.is_some() {
        let (backup_height, node_height) = (step.height, followed.len() - 1);
        let last_shared = backup_height.min(node_height);
        return Ok(Comparison { backup_height, node_height, last_shared, fault: fault_of(&step) });
    }
    let backup_plan = plan_of(backup, network)?;
    let kept = best_without(ledger.refused(), &backup_plan).chain;
    let already_valid = &kept[..=step.height - step.new_blocks];
    let last_shared = last_shared(&kept, &followed);
    let fault = fault_of(&step)
        .or_else(|| missing_block(&step, &followed, backup_plan.off_chain_blocks()))
        .or_else(|| damaged_block(&ledger, 0, already_valid));
    let fault = match fault {
        Some(fault) => Some(fault),
        None => lost_end(backup, network.0, &followed[last_shared..])?,
    };
    Ok(Comparison {
        backup_height: step.height,
        node_height: followed.len() - 1,
        last_shared,
        fault,
    })
}

/// A backup whose end is lost, just between two blocks, looks like an old one. Its files `rev*.dat` know better: they have the coins of blocks that it lacks.
/// `followed` is the chain of the node after the last block that both have, this one included. A few blocks may have come while somebody copied a node that was
/// running: a node goes on from there.
fn lost_end(
    backup: &Path,
    magic: NetworkMagic,
    followed: &[IndexedBlock],
) -> Result<Option<String>, String> {
    let Some(block) = followed.get(MOST_BLOCKS_LATE) else { return Ok(None) };
    let is_lost = is_next_block_lost(&block.block_hash, backup, magic)?;
    Ok(is_lost.then(|| {
        "its end is lost: its files rev*.dat are those of a node that had more blocks".to_owned()
    }))
}

fn plan_of(
    folder: &Path,
    (magic, parameters): (NetworkMagic, &ChainParameters),
) -> Result<ChainPlan, String> {
    let named = |error: String| format!("{}: {error}", folder.display());
    let directory = BlockDirectory::open(folder, magic).map_err(|error| error.to_string())?;
    let first = parameters.genesis_block_hash();
    plan_chain(&directory, first, ChainEnd::MostWork, threads())
        .map_err(|error| named(error.to_string()))
}

fn threads() -> NonZeroUsize {
    thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)
}

fn fault_of(step: &Step) -> Option<String> {
    if step.lost.is_some() {
        return step.lost_in_words();
    }
    let refusal = step.refusal.as_ref().filter(|refusal| !refusal.may_be_refused_by_the_node);
    refusal.map(|refusal| format!("block {}: {}", refusal.height, refusal.why))
}

/// Blocks that follow nothing in the backup wait for one that is missing. Not all of them: a block that lost, once damaged, follows nothing
/// either, and nobody needs it. The chain of the node tells them apart, as far as it goes.
fn missing_block(
    step: &Step,
    followed: &[IndexedBlock],
    others: &[IndexedBlock],
) -> Option<String> {
    let next = step.height + 1;
    let is_missing = if followed.len() < next {
        step.waiting_blocks > 0
    } else {
        let after = followed.iter().skip(next + 1);
        let after: HashSet<BlockHash> = after.map(|block| block.block_hash).collect();
        others.iter().any(|block| after.contains(&block.block_hash))
    };
    let waiting = match step.unlinked_blocks {
        1 => "another one waits".to_owned(),
        count => format!("{count} others wait"),
    };
    is_missing.then(|| format!("block {next} is missing, {waiting} after it"))
}

/// Both start with the first block of the network.
fn last_shared(kept: &[IndexedBlock], followed: &[IndexedBlock]) -> usize {
    let pairs = kept.iter().zip(followed);
    pairs.take_while(|(one, other)| one.block_hash == other.block_hash).count().saturating_sub(1)
}
