//! A node for your tests: it gives the blocks of a file to a wallet, an explorer or a crawler that you are writing.
//!
//! `serve-chain <address> <mainnet|testnet4|signet|regtest> <file of blocks>`, a block a line, in hexadecimal, from block 0 on. It
//! starts ten blocks before the end, and has a new one every five seconds.

use std::fs;
use std::net::TcpListener;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::network::Network;

mod chain;
#[path = "../shared/listen.rs"]
mod listen;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/nodes.rs"]
mod nodes;

use chain::{Chain, read_blocks};
use listen::listen;
use networks::network_called;
use nodes::{end_with, note, print, words_of_the_command};

const PATIENCE: Duration = Duration::from_secs(30);
const BLOCKS_TO_COME: usize = 10;
const TIME_BETWEEN_BLOCKS: Duration = Duration::from_secs(5);
const MOST_CALLERS: usize = 100;

fn main() -> ExitCode {
    let words = words_of_the_command();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let ([address, network, file], option) = (match words.as_slice() {
        [first @ .., option] if first.len() == 3 => (first, Some(*option)),
        all => (all, None),
    }) else {
        return end_with("usage: serve-chain <address> <network> <file of blocks>");
    };
    match run(address, network, file, option) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

fn run(address: &str, network: &str, file: &str, option: Option<&str>) -> Result<(), String> {
    let network = network_called(network)?;
    let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    let blocks = read_blocks(&text, network).map_err(|error| format!("{file}: {error}"))?;
    let chain = Arc::new(Chain::new(blocks, BLOCKS_TO_COME, TIME_BETWEEN_BLOCKS));
    let listener = listen(address, option)?;
    print(format_args!("block {} on {address}", chain.height()));
    serve(&listener, network, &chain)
}

/// Answers every caller, a thread for each.
fn serve(listener: &TcpListener, network: Network, chain: &Arc<Chain>) -> ! {
    let settings = ConnectionSettings::new(network, PATIENCE);
    loop {
        let caller = PeerConnection::accept(listener, &settings);
        let Ok(caller) = caller.inspect_err(|_| thread::sleep(Duration::from_millis(10))) else {
            continue; // they have hung up already
        };
        if Arc::strong_count(chain) > MOST_CALLERS {
            continue;
        }
        let chain = Arc::clone(chain);
        thread::spawn(move || match chain.serve(caller) {
            Ok(()) => note("a caller has left"),
            Err(error) => note(format_args!("a caller was left: {error}")),
        });
    }
}

#[cfg(test)]
mod tests;
