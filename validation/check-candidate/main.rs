//! Judges one block as the network would, after the chain of a node: the block that you are about to send, or one that was refused.
//!
//! `check-candidate <folder blocks of the node> <mainnet|testnet4|signet|regtest> <folder of its own> <file of the block, in
//! hexadecimal>`. The first time, the whole chain is validated, and its coins are kept in the folder. The next times, only what came since.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../shared/branches.rs"]
mod branches;
mod candidate;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/ledger.rs"]
mod ledger;
#[path = "../shared/networks.rs"]
mod networks;
use candidate::{Verdict, judge};
use ledger::Ledger;
use networks::network_called;

fn main() -> ExitCode {
    command::run(|words| {
        let [blocks, network, folder, file] = words else {
            return Err("usage: check-candidate <folder blocks of the node> <network> \
                        <folder of its own> <block>"
                .into());
        };
        let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
        let candidate = hex::decode(text.trim()).map_err(|error| format!("{file}: {error}"))?;
        let ledger = Ledger::open(Path::new(blocks), network_called(network)?, Path::new(folder))?;
        match judge(&ledger, candidate)? {
            Verdict::Valid { height } => {
                writeln!(command::screen(), "a valid block {height}")?;
                Ok(ExitCode::SUCCESS)
            }
            Verdict::ValidOnceSubmitted { height } => {
                writeln!(
                    command::screen(),
                    "a valid block {height}, once submitblock has written the witness of its coinbase: \
                     sent in another way, it is refused, bad-witness-nonce-size"
                )?;
                Ok(ExitCode::SUCCESS)
            }
            Verdict::Refused { height, why } => {
                writeln!(command::screen(), "refused as block {height}: {why}")?;
                Ok(ExitCode::FAILURE)
            }
        }
    })
}

#[cfg(test)]
mod tests;
