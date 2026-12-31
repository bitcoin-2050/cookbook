//! Asks a node for one block by its hash, over the network, and prints what it pays. No other access is needed.
//!
//! `fetch-block <address of a node> <mainnet|testnet4|signet|regtest> <hash>`, such as 127.0.0.1:8333

use std::process::ExitCode;
use std::time::Duration;

use bitcoin2050_primitives::Block;

mod fetch;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/nodes.rs"]
mod nodes;

use fetch::block_from;
use networks::network_called;
use nodes::{end_with, node_at, print, words_of_the_command};

const PATIENCE: Duration = Duration::from_secs(30);

fn main() -> ExitCode {
    let words = words_of_the_command();
    let [address, network, hash] = words.as_slice() else {
        return end_with("usage: fetch-block <address of a node> <network> <hash of a block>");
    };
    match run(address, network, hash) {
        Ok(block) => {
            show(&block);
            ExitCode::SUCCESS
        }
        Err(error) => end_with(error),
    }
}

fn run(address: &str, network: &str, hash: &str) -> Result<Block, String> {
    let (node, network) = (node_at(address)?, network_called(network)?);
    let hash = hash.parse().map_err(|error| format!("{hash}: {error}"))?;
    block_from(node, network, hash, PATIENCE).map_err(|error| format!("{address}: {error}"))
}

fn show(block: &Block) {
    print(format_args!("block {}, after {}", block.block_hash(), block.header.previous_block_hash));
    for transaction in &block.transactions {
        print(transaction.txid());
        for output in &transaction.outputs {
            print(format_args!("    {}", output.value));
        }
    }
}

#[cfg(test)]
mod tests;
