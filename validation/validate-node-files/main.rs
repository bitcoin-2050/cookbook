//! Validates the whole chain that a node keeps on disk: every signature and every rule, from the first block.
//!
//! `validate-node-files <folder blocks of the node> <testnet4|signet|regtest>`. The node may be running. The coins stay in memory,
//! which fits a small network.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/branches.rs"]
mod branches;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/networks.rs"]
mod networks;
mod whole_chain;
use counted::counted;
use networks::network_called;
use whole_chain::{trouble_of, validate};

fn main() -> ExitCode {
    command::run(|words| {
        let [folder, network] = words else {
            return Err("usage: validate-node-files <folder blocks of the node> <network>".into());
        };
        if *network == "mainnet" {
            return Err("the coins of the main network do not fit in memory: \
                        validate-each-night keeps them on the disk"
                .into());
        }
        let chain = validate(Path::new(folder), network_called(network)?)?;
        let (height, name) = (chain.validated.tip.height, chain.validated.tip.block_hash);
        writeln!(command::screen(), "valid up to block {height}, {name}")?;
        writeln!(
            command::screen(),
            "{} unspent",
            counted(chain.validated.chain.set.coin_count(), "coin")
        )?;
        for refused in &chain.refused {
            writeln!(
                command::screen(),
                "the node also keeps a block that it must have refused: {refused}"
            )?;
        }
        trouble_of(&chain).map_or(Ok(ExitCode::SUCCESS), |trouble| Err(trouble.into()))
    })
}

#[cfg(test)]
mod tests;
