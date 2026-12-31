//! Adds up the blocks of a node, day by day, with the fees that people paid.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::io::ErrorKind;

use bitcoin2050_block_files::{IndexedBlock, NodeChain, UndoError, UndoErrorKind, UndoReader};
use bitcoin2050_primitives::TransactionView;

use crate::calendar::day_of;
use crate::whole_block::read_whole;

/// A node asks the others for so many, and waits until it has checked the first ones.
const MOST_BLOCKS_IN_ADVANCE: usize = 1_024;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Day {
    pub blocks: usize,
    pub transactions: usize,
    pub bytes: usize,
    pub fees_sats: i64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// The days, by their number since 1970. The time of a block is what its miner wrote: it may be an hour or two off.
    pub days: BTreeMap<u32, Day>,
    /// The last blocks that came, that are in no day yet: the node has not written what they spent.
    pub blocks_left: usize,
}

pub fn days_of(chain: &NodeChain) -> Result<Table, Box<dyn Error>> {
    let (mut blocks, mut spent) = (chain.reader(), chain.undo_reader());
    let mut table = Table::default();
    for (height, block) in chain.blocks() {
        let whole = read_whole(&mut blocks, height, block)?;
        let fees_sats = match fees_of(&mut spent, block, &whole.transactions) {
            Ok(fees_sats) => fees_sats,
            Err(error) => {
                table.blocks_left = blocks_not_checked_yet(chain, height, error.as_ref())
                    .ok_or_else(|| format!("block {height}: {error}"))?;
                return Ok(table);
            }
        };
        let day = table.days.entry(day_of(whole.header.time)).or_default();
        day.blocks += 1;
        day.transactions += whole.transactions.len();
        day.bytes += usize::try_from(block.location.block_size_bytes)?;
        day.fees_sats += fees_sats;
    }
    Ok(table)
}

/// A node writes a block down as soon as it comes, and what the block spends once it has checked it, a moment later. One that catches up has a thousand blocks
/// in advance. This gives how many there are from `height` on, or nothing if the coins of this block are lost: then those of a later one are there.
fn blocks_not_checked_yet(
    chain: &NodeChain,
    height: u32,
    error: &(dyn Error + 'static),
) -> Option<usize> {
    let kind = &error.downcast_ref::<UndoError>()?.kind;
    let is_not_there = matches!(
        kind,
        UndoErrorKind::NoRecord
            | UndoErrorKind::RecordClaimedByTwoBlocks
            | UndoErrorKind::Unreadable { reason: ErrorKind::NotFound }
    );
    let blocks_left = chain.blocks().skip(usize::try_from(height).ok()?).count();
    // The first block of a chain spends nothing: no coins at all is a copy without the files `rev*.dat`.
    if !is_not_there || height <= 1 || blocks_left > MOST_BLOCKS_IN_ADVANCE {
        return None;
    }
    // The node checks the blocks in their order. The next one, the second, the fourth and so on are enough to know.
    let mut spent = chain.undo_reader();
    let steps = (0..u32::BITS).map(|power| 1 << power);
    let mut later = steps.map_while(|step: u32| chain.block_at(height.checked_add(step)?));
    let is_lost = later.any(|block| spent.read_undo(block).is_ok());
    if is_lost { None } else { Some(blocks_left) }
}

/// What the transactions spend, less what they give. A block does not say what its inputs hold: the node keeps it
/// in its files `rev*.dat`.
fn fees_of(
    spent: &mut UndoReader<'_>,
    block: &IndexedBlock,
    transactions: &[TransactionView<'_>],
) -> Result<i64, Box<dyn Error>> {
    let mut fees_sats = 0;
    for coin in spent.read_undo(block)?.decode()?.iter().flatten() {
        fees_sats += i64::try_from(coin.amount_sats)?;
    }
    // The first transaction takes the fees, and spends nothing.
    for transaction in transactions.iter().skip(1) {
        fees_sats -= transaction.outputs().iter().map(|output| output.value().0).sum::<i64>();
    }
    Ok(fees_sats)
}
