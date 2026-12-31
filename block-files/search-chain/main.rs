//! Finds a text in everything that people wrote in a chain: the messages of miners, the outputs of data, the witnesses.
//!
//! `search-chain <folder blocks of the node> <network> <text>`. Every processor works; it prints what it finds as it finds it. It ends as
//! `grep` does: with 0 when the text is there, 1 when it is nowhere, 2 when the search could not be done.

use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::thread;

use bitcoin2050_block_files::NodeChain;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/network.rs"]
mod network;
#[path = "../shared/whole_block.rs"]
mod whole_block;

mod texts;
use texts::{Finding, search};

/// Whoever takes a failure for a "no" would stop looking: the two do not end in the same way.
const FAILED: u8 = 2;

fn main() -> ExitCode {
    ended(run())
}

fn ended(outcome: Result<usize, Box<dyn Error>>) -> ExitCode {
    match outcome {
        Ok(0) => {
            eprintln!("search-chain: this text is nowhere in the chain");
            ExitCode::FAILURE
        }
        outcome => {
            command_line::ended_with("search-chain", outcome.map(|_| ()), ExitCode::from(FAILED))
        }
    }
}

/// Gives how many places hold the text.
fn run() -> Result<usize, Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [folder, network, text] = arguments.as_slice() else {
        return Err("usage: search-chain <folder `blocks`> <network> <text>".into());
    };
    if text.is_empty() {
        return Err("give a text to look for".into());
    }
    let magic = network::magic_of(network)?;
    let chain = NodeChain::open(Path::new(folder), magic)?;
    let threads = thread::available_parallelism()?.get();
    let outcome = search(&chain, text.as_bytes(), threads, |finding| {
        let Finding { height, txid, place, text } = finding;
        writeln!(io::stdout(), "block {height}, {txid}, {place}: {text}")
    });
    outcome.map_err(|error| error as Box<dyn Error>)
}

#[cfg(test)]
mod tests;
