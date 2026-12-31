//! Checks where every coin of a chain goes, on all the threads, from the last block to the first.
//!
//! `check-in-any-order <folder blocks of the node> <network> <hints>`, with the hints that `make-hints` writes, or that
//! somebody else gives you: they are not trusted.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_block_files::NodeChain;

mod coins;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/rest.rs"]
mod rest;
use coins::{Unspent, check};
use counted::counted;
use networks::network_called;
use rest::refuse_a_rest;

fn main() -> ExitCode {
    command::run(|words| {
        let [blocks, network, hints] = words else {
            return Err(
                "usage: check-in-any-order <folder blocks of the node> <network> <hints>".into()
            );
        };
        let (magic, parameters) = network_called(network)?;
        let chain = NodeChain::open(Path::new(blocks), magic)?;
        let hints = fs::read(hints).map_err(|error| format!("{hints}: {error}"))?;
        let threads = std::thread::available_parallelism()?.get();
        let unspent = check(&chain, parameters, &hints, threads);
        let unspent = unspent.map_err(|error| error.to_string())?;
        let Unspent { up_to, count, amount_sats } = unspent;
        writeln!(
            command::screen(),
            "up to block {up_to}: {} unspent, {amount_sats} satoshis",
            counted(count, "coin")
        )?;
        refuse_a_rest(&chain, up_to)?;
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
mod tests;
