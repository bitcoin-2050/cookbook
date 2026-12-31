//! Takes every sound block out of the files of a damaged disk, and writes them in new files.
//!
//! `rescue-blocks <folder blocks> <network> <new folder>`. What is damaged is named; the old folder is only read.

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_block_files::BlockDirectory;
use bitcoin2050_consensus::Network;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/network.rs"]
mod network;

#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod rescue;
use counted::counted;
use rescue::{Rescue, rescue};

fn main() -> ExitCode {
    command_line::ended("rescue-blocks", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [damaged, network, new_folder] = arguments.as_slice() else {
        return Err("usage: rescue-blocks <folder `blocks`> <network> <new folder>".into());
    };
    let directory = BlockDirectory::open(Path::new(damaged), network::magic_of(network)?)?;
    let rules = rules_of(network)?;
    let outcome = rescue(&directory, rules, Path::new(new_folder), |line| {
        // The rescue goes on, even when nobody reads what it says any more.
        let _ = writeln!(command_line::screen(), "{line}");
    })?;

    let Rescue { saved, damaged, mended, holes } = outcome;
    writeln!(
        command_line::screen(),
        "saved: {}, damaged places: {damaged}, holes in the chain: {holes}",
        counted(saved, "block")
    )?;
    if damaged > mended || holes > 0 {
        return Err("some blocks are lost: the lines above say where, and which ones".into());
    }
    if damaged > 0 {
        return Err("every block is saved, and this disk no longer keeps what it is given".into());
    }
    Ok(())
}

fn rules_of(network: &str) -> Result<Network, String> {
    match network {
        "mainnet" => Ok(Network::Mainnet),
        "testnet4" => Ok(Network::Testnet4),
        "signet" => Ok(Network::Signet),
        "regtest" => Ok(Network::Regtest),
        other => Err(format!("no network is called `{other}`")),
    }
}

#[cfg(test)]
mod tests;
