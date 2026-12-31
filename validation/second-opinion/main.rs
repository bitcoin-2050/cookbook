//! Lives beside a node, and judges each block that it takes. When the two disagree, it says so and stops.
//!
//! `second-opinion <folder blocks of the node> <mainnet|testnet4|signet|regtest> <folder of its own> [once] [-- <command>]`. With `once`, it
//! looks one time and ends. The first look validates the whole chain; the next ones, the new blocks. The command gives the height of the
//! node, its answer to `getblockcount`: with it, a good block that the node refuses is told too.

use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/branches.rs"]
mod branches;
#[path = "../shared/command.rs"]
mod command;
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/ledger.rs"]
mod ledger;
#[path = "../shared/networks.rs"]
mod networks;
mod node;
mod opinion;
use networks::network_called;
use opinion::{Looks, watch};

fn main() -> ExitCode {
    command::run(|words| {
        let (words, command) = match words.iter().position(|word| *word == "--") {
            Some(place) => (&words[..place], Some(&words[place + 1..])),
            None => (words, None),
        };
        let (blocks, network, folder, looks) = match words {
            [blocks, network, folder] => (blocks, network, folder, Looks::ForEver),
            [blocks, network, folder, "once"] => (blocks, network, folder, Looks::Once),
            _ => {
                return Err("usage: second-opinion <folder blocks of the node> <network> \
                            <folder of its own> [once] [-- <command that gives the height of the node>]"
                    .into());
            }
        };
        watch(Path::new(blocks), network_called(network)?, Path::new(folder), command, looks)?;
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
mod tests;
