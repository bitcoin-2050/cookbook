//! Finds the nodes of a network: calls one, asks it for the addresses that it knows, calls those, and so on.
//!
//! `find-nodes <address of a node> <mainnet|testnet4|signet|regtest> <how many>` prints a line for each node that answered.

use std::error::Error;
use std::process::ExitCode;
use std::time::Duration;

use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::session::LocalNode;

mod explore;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/nodes.rs"]
mod nodes;

use explore::{FoundNode, explore};
use networks::network_called;
use nodes::{end_with, node_at, show, words_of_the_command};

/// Most addresses lead nowhere, a machine that is off or behind a router, and take all of this time.
const PATIENCE: Duration = Duration::from_secs(10);

fn main() -> ExitCode {
    let words = words_of_the_command();
    let [address, network, wanted] = words.as_slice() else {
        return end_with("usage: find-nodes <address of a node> <network> <how many>");
    };
    match run(address, network, wanted) {
        Ok(0) => end_with(format_args!("{address}: this node does not answer")),
        Ok(found) => {
            eprintln!("nodes that answered: {found}");
            ExitCode::SUCCESS
        }
        Err(error) => end_with(error),
    }
}

fn run(address: &str, network: &str, wanted: &str) -> Result<usize, Box<dyn Error>> {
    let (first, network) = (node_at(address)?, network_called(network)?);
    let wanted = wanted.parse().map_err(|error| format!("{wanted}: {error}"))?;
    if wanted == 0 {
        return Err("ask for one node at least".into());
    }
    let me = LocalNode::client(UserAgent::new(b"/my-map:0.1/".to_vec())?);
    Ok(explore(first, network, wanted, &me, PATIENCE, |node| {
        let FoundNode { address, software, height, answered_in, .. } = node;
        show(format_args!("{address} {software} height {height}, {} ms", answered_in.as_millis()));
    }))
}

#[cfg(test)]
mod tests;
