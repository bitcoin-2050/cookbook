//! The block to mine, each time that a node has a better one.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use bitcoin2050_ipc::node_client::{
    BlockTemplateClient, CreateOptions, MiningClient, NodeConnection, WaitOptions,
};
use bitcoin2050_primitives::{BlockHash, BlockHeader};

/// How long the node may take to answer. A node that is frozen closes nothing: only this tells.
const PATIENCE: Duration = Duration::from_secs(10);
const CATCHING_UP: &str = "the node still fetches the chain, and gives no block to mine before the last one: ask it again later";
/// The node answers after a minute even without a better block, which shows that it is still there.
const LONGEST_WAIT_MS: f64 = 60_000.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub previous_block: BlockHash,
    pub transaction_count: usize,
    pub fees_sats: i64,
}

/// Why this work is better than the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    FirstWork,
    NewBlock,
    BetterFees,
    /// On a test network, the difficulty falls when no block comes for twenty minutes.
    EasierBlock,
}

/// Calls the node, and gives each better block to `see`, with the template to mine it. `fees_sats` is how many more satoshis are worth
/// a change. It comes back when the node is gone.
pub fn follow(
    socket: &Path,
    fees_sats: i64,
    see: impl FnMut(Reason, &Work, &BlockTemplateClient),
) -> Result<(), Box<dyn Error>> {
    let node = NodeConnection::connect_within(socket, "follow-work", PATIENCE)?;
    follow_on(&node, fees_sats, see)
}

pub fn follow_on(
    node: &NodeConnection,
    fees_sats: i64,
    mut see: impl FnMut(Reason, &Work, &BlockTemplateClient),
) -> Result<(), Box<dyn Error>> {
    let mut template = block_to_mine(&node.make_mining()?)?;
    let (mut work, mut bits) = work_of(&template)?;
    see(Reason::FirstWork, &work, &template);
    let options =
        WaitOptions { timeout_ms: Some(LONGEST_WAIT_MS), fee_threshold_sats: Some(fees_sats) };
    loop {
        // Nothing after a minute without a better block, or when the node stops: then the next call is an error.
        let Some(better) = template.wait_next(options)? else {
            template.get_block_header()?;
            continue;
        };
        let (better_work, better_bits) = work_of(&better)?;
        let new_fees_sats = better_work.fees_sats.saturating_sub(work.fees_sats);
        let reason = if better_work.previous_block != work.previous_block {
            Reason::NewBlock
        } else if new_fees_sats > 0 && new_fees_sats >= fees_sats {
            Reason::BetterFees
        } else if better_bits != bits {
            Reason::EasierBlock
        } else {
            // On a test network, when the last block is old, a node answers each second: small fees add up until they are worth a change.
            continue;
        };
        see(reason, &better_work, &better);
        (template, work, bits) = (better, better_work, better_bits);
    }
}

/// Before its last block, a node makes whoever asks wait. A test chain whose blocks are old looks the same to it, and when nobody else mines there, it
/// would wait for ever: there, we ask for the block at once.
fn block_to_mine(mining: &MiningClient) -> Result<BlockTemplateClient, Box<dyn Error>> {
    let is_test_chain = mining.is_test_chain()?;
    if !is_test_chain && mining.is_initial_block_download()? {
        return Err(CATCHING_UP.into());
    }
    let may_wait = is_test_chain.then_some(false);
    let template = mining.create_new_block(CreateOptions::default(), may_wait)?;
    Ok(template.ok_or("the node gave no block")?)
}

/// The work, and how hard it is, as the header says it.
fn work_of(template: &BlockTemplateClient) -> Result<(Work, u32), Box<dyn Error>> {
    let header = BlockHeader::decode_exact(&template.get_block_header()?)?;
    let fees = template.get_tx_fees()?;
    let work = Work {
        previous_block: header.previous_block_hash,
        transaction_count: fees.len(),
        fees_sats: fees.iter().sum(),
    };
    Ok((work, header.bits))
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::FirstWork => "first work",
            Self::NewBlock => "new block",
            Self::BetterFees => "better fees",
            Self::EasierBlock => "easier block",
        })
    }
}
