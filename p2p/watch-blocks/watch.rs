//! Each new block, in order, whatever happens to the node or to us.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::time::Duration;

use bitcoin2050_p2p::client::{fetch_block, ping, wait_for_blocks};
use bitcoin2050_p2p::connection::PeerConnection;
use bitcoin2050_p2p::message::ServiceFlags;
use bitcoin2050_primitives::Block;

use crate::headers::Headers;

/// A node that keeps little has its last 288 blocks.
const MOST_BLOCKS_BACK: u32 = 288;
/// Without the file of the headers, nobody knows whether the last blocks told are still in the chain: these are told again.
const BLOCKS_THAT_MAY_HAVE_LOST: u32 = 10;

/// What the program that watches is told.
#[derive(Debug, PartialEq)]
pub enum News {
    /// Keep it under its height, in place of any block that you have there or above: stopped just after a block was told, we tell that
    /// one again, or the one that took its place meanwhile.
    Block { height: u32, block: Box<Block> },
    /// Another branch won: the blocks told above this height count no more.
    Replaced { above: u32 },
    /// We were away for long, and this node keeps its last blocks only: those up to this height are not told.
    TooOld { up_to: u32 },
}

/// Where we are in the chain. The file of the headers ends at the last block told. It grows after each: stopped in between, we tell that
/// block again, and lose none.
pub struct Watcher {
    headers: Headers,
    /// The first time, what was there before us is not new.
    has_started: bool,
    /// The last block that your program has, when it told us: it knows better than the file.
    known_up_to: Option<u32>,
}

impl Watcher {
    pub fn new(headers: Headers) -> Self {
        Self { has_started: headers.has_a_file(), headers, known_up_to: None }
    }

    /// For a program that writes down up to which height it has the blocks. It goes on from there, even when the file of the headers was lost, or
    /// when one of the two is a copy of another day.
    pub fn after(headers: Headers, height: u32) -> Self {
        Self { has_started: true, headers, known_up_to: Some(height) }
    }

    /// Up to where the blocks were told. After a first time, that is where the chain was.
    pub fn height(&self) -> u32 {
        self.headers.kept_height()
    }
}

/// Tells the blocks that came since the last time, then each new one. Ends when the node is gone, or when `tell` has failed.
pub fn watch(
    node: &mut PeerConnection,
    watcher: &mut Watcher,
    patience: Duration,
    mut tell: impl FnMut(News) -> Result<(), Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    loop {
        catch_up(node, watcher, patience, &mut tell)?;
        while wait_for_blocks(node, patience)?.is_empty() {
            // A node that is frozen does not hang up: only a question tells.
            ping(node, patience)?;
        }
    }
}

/// Tells the blocks that the node has and that were not told yet. The first time, there are none: we only learn where the chain is.
pub fn catch_up(
    node: &mut PeerConnection,
    watcher: &mut Watcher,
    patience: Duration,
    mut tell: impl FnMut(News) -> Result<(), Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let headers = &mut watcher.headers;
    headers.sync(node)?;
    let tip_height = headers.chain.tip_height();
    if !watcher.has_started {
        headers.keep_up_to(tip_height)?;
        watcher.has_started = true;
        return Ok(());
    }
    if let Some(known) = watcher.known_up_to.take() {
        // The file ends at the last block told, or just before. Otherwise it was lost, or one of the two is of another day.
        if !headers.has_a_file() || headers.kept_height() > known {
            let sure = known.saturating_sub(BLOCKS_THAT_MAY_HAVE_LOST).min(tip_height);
            headers.go_back_to(sure);
            headers.keep_up_to(sure)?;
        }
    }
    if headers.has_lost_blocks() {
        let above = headers.kept_height();
        tell(News::Replaced { above })?;
        headers.keep_up_to(above)?; // they have heard it: the file forgets those blocks too
    }
    let oldest = tip_height.saturating_sub(MOST_BLOCKS_BACK);
    if headers.kept_height() < oldest && !keeps_every_block(node) {
        tell(News::TooOld { up_to: oldest })?;
        headers.keep_up_to(oldest)?;
    }
    for height in headers.kept_height() + 1..=tip_height {
        let hash = headers.chain.hash_at(height).ok_or("a header is missing")?;
        let block = Box::new(fetch_block(node, hash, patience)?);
        tell(News::Block { height, block })?;
        headers.keep_up_to(height)?;
    }
    Ok(())
}

fn keeps_every_block(node: &PeerConnection) -> bool {
    node.peer_version().is_some_and(|version| version.services.contains(ServiceFlags::NETWORK))
}
