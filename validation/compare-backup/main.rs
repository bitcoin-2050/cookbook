//! Tells whether the backup of a node is good: every block in it whole and valid, and a chain from which the node could start again.
//!
//! `compare-backup <folder blocks of the node> <folder blocks of the backup> <mainnet|testnet4|signet|regtest> <folder of its own>`

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

mod backup;
#[path = "../shared/branches.rs"]
mod branches;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/ledger.rs"]
mod ledger;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/old_blocks.rs"]
mod old_blocks;
use backup::compare;
use networks::network_called;

fn main() -> ExitCode {
    command::run(|words| {
        let [node, backup, network, own] = words else {
            return Err("usage: compare-backup <blocks of the node> <blocks of the backup> \
                        <network> <folder of its own>"
                .into());
        };
        let network = network_called(network)?;
        let found = compare(Path::new(node), Path::new(backup), network, Path::new(own))?;
        writeln!(command::screen(), "the backup is valid up to block {}", found.backup_height)?;
        match found.verdict() {
            Ok(words) => {
                writeln!(command::screen(), "GOOD: {words}")?;
                Ok(ExitCode::SUCCESS)
            }
            Err(words) => {
                writeln!(command::screen(), "BAD: {words}")?;
                Ok(ExitCode::FAILURE)
            }
        }
    })
}

#[cfg(test)]
mod tests;
