//! Keeps the unspent coins of a chain in a folder, from the files of a node. The recipe is in `coins.rs`.
//!
//! `follow-chain <folder blocks of the node> <network> <folder of coins>`: once, then after each block or once a day. Stop it at any
//! moment, a power cut included: it goes on from there.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

mod coins;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
use counted::counted;

use bitcoin2050_block_files::{NetworkMagic, NodeChain};
use coins::{Step, follow};

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let [blocks, network, folder] = words.as_slice() else {
        return Err("usage: follow-chain <folder `blocks`> <network> <folder of coins>".into());
    };
    let network = network_called(network)?;
    let chain = NodeChain::open(Path::new(blocks), network)
        .map_err(|error| format!("{blocks}: {error}"))?;
    let store = follow(&chain, Path::new(folder), |step| match step {
        Step::At { height } => eprintln!("block {height}"),
        Step::WentBack { height, block_hash } => {
            eprintln!("went back from block {height} {block_hash}");
        }
    })
    .map_err(|error| format!("{folder}: {error}"))?;
    let height = store.last_commit().tag.height;
    command::say(format!("{} after block {height}", counted(store.coin_count(), "coin")))
}

fn network_called(name: &str) -> Result<NetworkMagic, String> {
    match name {
        "mainnet" => Ok(NetworkMagic::MAINNET),
        "testnet4" => Ok(NetworkMagic::TESTNET4),
        "signet" => Ok(NetworkMagic::SIGNET),
        "regtest" => Ok(NetworkMagic::REGTEST),
        other => Err(format!("{other}: a network is mainnet, testnet4, signet or regtest")),
    }
}

#[cfg(test)]
mod tests;
