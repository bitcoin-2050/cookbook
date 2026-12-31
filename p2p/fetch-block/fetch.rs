//! One block, from any node, by its hash.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::net::SocketAddr;
use std::time::Duration;

use bitcoin2050_p2p::client::{call_node, fetch_block};
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::{LocalNode, SessionError};
use bitcoin2050_primitives::{Block, BlockHash};

/// Asks the node for the block of this hash. What it sends is checked: another block, or a transaction that was changed, is an error.
/// Whether the block is in the chain, and valid, is not known.
pub fn block_from(
    address: SocketAddr,
    network: Network,
    hash: BlockHash,
    patience: Duration,
) -> Result<Block, SessionError> {
    let software = UserAgent::new(b"/my-explorer:0.1/".to_vec());
    let me = LocalNode::client(software.map_err(SessionError::OwnMessage)?);
    let mut node = call_node(address, network, &me, patience)?;
    fetch_block(&mut node, hash, patience)
}
