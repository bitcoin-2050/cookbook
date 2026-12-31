//! A node that has the blocks of a file, and nothing else.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::fmt::Display;
use std::time::{Duration, Instant};

use bitcoin2050_p2p::connection::{ConnectionError, PeerConnection};
use bitcoin2050_p2p::message::{
    HeadersMessage, InventoryList, NetworkMessage, ServiceFlags, UserAgent,
};
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::{LocalNode, answer_routine_message, complete_handshake};
use bitcoin2050_p2p::v2_transport::Role;
use bitcoin2050_primitives::{Block, BlockHash, hex};

/// How long a caller may take to say hello.
const PATIENCE: Duration = Duration::from_secs(30);
/// How often a caller who says nothing is told of the new blocks.
const TURN: Duration = Duration::from_millis(200);
/// A `headers` message holds two thousand at most.
const MOST_HEADERS: usize = 2_000;

/// The blocks, a line for each, in hexadecimal: block 0 of the network, then each after the one before.
pub fn read_blocks(text: &str, network: Network) -> Result<Vec<Block>, Box<dyn Error>> {
    let mut blocks: Vec<Block> = Vec::new();
    for (number, line) in (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty()) {
        let in_line = |error: &dyn Display| format!("line {number}: {error}");
        let bytes = hex::decode(line.trim()).map_err(|error| in_line(&error))?;
        let block = Block::decode_exact(&bytes).map_err(|error| in_line(&error))?;
        match blocks.last() {
            None if block.block_hash() != network.genesis_block_hash() => {
                return Err(in_line(&"the first block must be block 0 of this network").into());
            }
            Some(last) if last.block_hash() != block.header.previous_block_hash => {
                return Err(in_line(&"this block does not follow the last one").into());
            }
            _ => blocks.push(block),
        }
    }
    if blocks.is_empty() {
        return Err("there is no block in this file".into());
    }
    Ok(blocks)
}

pub struct Chain {
    blocks: Vec<Block>,
    heights: HashMap<BlockHash, usize>,
    first_height: usize,
    started: Instant,
    time_between_blocks: Duration,
}

impl Chain {
    pub fn new(blocks: Vec<Block>, blocks_to_come: usize, time_between_blocks: Duration) -> Self {
        let heights =
            blocks.iter().enumerate().map(|(height, block)| (block.block_hash(), height)).collect();
        let first_height = blocks.len().saturating_sub(1 + blocks_to_come);
        let started = Instant::now();
        Self { blocks, heights, first_height, started, time_between_blocks }
    }

    #[cfg(test)]
    pub fn started_at(&mut self, started: Instant) {
        self.started = started;
    }

    /// The last block that there is now.
    pub fn height(&self) -> usize {
        // Without any time between them, all have come.
        let time_between_blocks = self.time_between_blocks.as_nanos();
        let new_blocks = self.started.elapsed().as_nanos().checked_div(time_between_blocks);
        let new_blocks = new_blocks.and_then(|count| usize::try_from(count).ok());
        let height = self.first_height.saturating_add(new_blocks.unwrap_or(usize::MAX));
        height.min(self.blocks.len().saturating_sub(1))
    }

    /// The height of a block, unless it is still to come.
    fn height_of(&self, hash: BlockHash) -> Option<usize> {
        self.heights.get(&hash).copied().filter(|height| *height <= self.height())
    }

    /// Answers one caller, until they leave.
    pub fn serve(&self, mut caller: PeerConnection) -> Result<(), Box<dyn Error>> {
        let mut told_height = self.height();
        let me = LocalNode {
            services: ServiceFlags::NETWORK.union(ServiceFlags::WITNESS),
            start_height: i32::try_from(told_height)?,
            ..LocalNode::client(UserAgent::new(b"/my-test-node:0.1/".to_vec())?)
        };
        complete_handshake(&mut caller, &me, Role::Responder, PATIENCE)?;
        loop {
            let height = self.height();
            if height > told_height {
                caller.send(&self.headers_after(told_height)?)?;
                told_height = height;
            }
            caller.set_deadline(Some(Instant::now() + TURN));
            let received = caller.receive();
            caller.set_deadline(None);
            match received {
                Ok(message) => self.answer(&mut caller, message)?,
                Err(ConnectionError::DeadlinePassed) => {}
                Err(ConnectionError::PeerClosed) => return Ok(()),
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn answer(
        &self,
        caller: &mut PeerConnection,
        message: NetworkMessage,
    ) -> Result<(), Box<dyn Error>> {
        match message {
            // "Here are some blocks that I have, the last ones first: what comes next?"
            NetworkMessage::GetHeaders(request) => {
                let known = request.locator.hashes().iter().find_map(|hash| self.height_of(*hash));
                caller.send(&self.headers_after(known.unwrap_or(0))?)?;
            }
            NetworkMessage::GetData(request) => {
                for entry in request.entries() {
                    let answer = match self.height_of(BlockHash::from_hash(entry.hash)) {
                        Some(height) => {
                            NetworkMessage::Block(Box::new(self.blocks[height].clone()))
                        }
                        None => NetworkMessage::NotFound(InventoryList::new(vec![*entry])?),
                    };
                    caller.send(&answer)?;
                }
            }
            // A `ping`, for instance. The rest asks for nothing that we have.
            other => drop(answer_routine_message(caller, other)?),
        }
        Ok(())
    }

    fn headers_after(&self, height: usize) -> Result<NetworkMessage, Box<dyn Error>> {
        let blocks = self.blocks.iter().take(self.height() + 1);
        let headers = blocks.skip(height + 1).take(MOST_HEADERS);
        let headers = HeadersMessage::new(headers.map(|block| block.header).collect())?;
        Ok(NetworkMessage::Headers(headers))
    }
}
