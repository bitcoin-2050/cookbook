//! Mines on the blocks that a node prepares, asked through its local socket: no RPC, no JSON. A second client waits for
//! better work, so that the miner never works on an old block.
//!
//! `solo-miner <socket of the node> <mainnet|testnet4|signet|regtest> <address to pay> <blocks to mine>`
//!
//! Start the node with `-ipcbind=unix`: the socket is `node.sock`, in its data folder. On the main network a processor
//! would search for centuries: this is for regtest, and shows what a real miner sends to its machines.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use bitcoin2050_consensus::NetworkParameters;
use bitcoin2050_ipc::node_client::NodeConnection;
use bitcoin2050_primitives::address::{AddressPrefixes, decode_destination};

#[path = "../shared/command_line.rs"]
mod command_line;
mod miner;

use command_line::note;
use miner::{Outcome, mine, new_template, watch};

const USAGE: &str =
    "give the socket of the node, the network, the address to pay, and how many blocks";
/// How long the node may take to answer. A node that is frozen closes nothing: only this tells.
const PATIENCE: Duration = Duration::from_secs(10);

fn main() -> ExitCode {
    command_line::ended("solo-miner", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let [socket, network, address, count] = words.as_slice() else {
        return Err(USAGE.into());
    };
    let (parameters, prefixes) = match network.as_str() {
        "mainnet" => (&NetworkParameters::MAINNET, &AddressPrefixes::MAINNET),
        "testnet4" => (&NetworkParameters::TESTNET4, &AddressPrefixes::TEST_CHAINS),
        "signet" => (&NetworkParameters::SIGNET, &AddressPrefixes::TEST_CHAINS),
        "regtest" => (&NetworkParameters::REGTEST, &AddressPrefixes::REGTEST),
        other => {
            let known = "mainnet, testnet4, signet or regtest";
            return Err(format!("no network is called {other}: say {known}").into());
        }
    };
    let payout = decode_destination(address, prefixes);
    let payout = payout.map_err(|error| match AddressPrefixes::of_address(address) {
        Some(_) => format!("{address}: this is an address of another network than {network}"),
        None => format!("{address}: {error}"),
    })?;
    let payout = payout.script_pubkey();
    let mut left: u32 =
        count.parse().map_err(|_| format!("{count}: this is not a number of blocks"))?;

    let node = NodeConnection::connect_within(Path::new(socket), "miner", PATIENCE)
        .map_err(|error| format!("{socket}: {error}"))?;
    let mining = node.make_mining()?;
    // The calls of one client wait for each other: the one that watches is another.
    let watched = new_template(&node.make_mining()?)?;
    let (sender, better_work) = channel();
    thread::spawn(move || watch(watched, &sender));

    while left > 0 {
        let template = new_template(&mining)?;
        match mine(&template, parameters, &payout, &better_work)? {
            Outcome::Accepted(header) => {
                note(format_args!("block {} accepted", header.block_hash()));
                left -= 1;
            }
            Outcome::BetterWork => note("better work: starting again"),
            Outcome::CameSecond => note("another block came first: starting again"),
            Outcome::NoNonceLeft => note("no nonce works: starting again"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
