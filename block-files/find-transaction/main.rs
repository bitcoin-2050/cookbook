//! Finds the blocks of some transactions in the files of a node, without any index: it reads the chain from its end.
//!
//! `find-transaction <folder blocks of the node> <network> <transaction identifier>…`

use std::collections::HashSet;
use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_block_files::{NodeChain, Txid};

#[path = "../shared/calendar.rs"]
mod calendar;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/network.rs"]
mod network;
#[path = "../shared/whole_block.rs"]
mod whole_block;
use calendar::{date_of, day_of};

mod payments;
use payments::{Place, find};

fn main() -> ExitCode {
    command_line::ended("find-transaction", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [folder, network, txids @ ..] = arguments.as_slice() else {
        return Err("usage: find-transaction <folder `blocks`> <network> <transaction>…".into());
    };
    let wanted = read_txids(txids)?;
    let magic = network::magic_of(network)?;
    let chain = NodeChain::open(Path::new(folder), magic)?;
    let missing = find(&chain, wanted, |place| {
        let Place { txid, height, position, time, .. } = place;
        let day = date_of(day_of(time));
        Ok(writeln!(
            command_line::screen(),
            "{txid}: {day}, block {height}, transaction {position}"
        )?)
    })?;
    if missing.is_empty() {
        return Ok(());
    }
    let mut missing: Vec<String> = missing.iter().map(Txid::to_string).collect();
    missing.sort();
    Err(format!("no block of the chain has {}", missing.join(", ")).into())
}

fn read_txids(words: &[String]) -> Result<HashSet<Txid>, String> {
    if words.is_empty() {
        return Err("give one transaction or more to look for".to_owned());
    }
    words.iter().map(|word| word.parse().map_err(|error| format!("{word}: {error}"))).collect()
}

#[cfg(test)]
mod tests;
