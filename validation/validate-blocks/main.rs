//! Validates a chain given as blocks, from the first one on, and says why when it is not valid.
//!
//! `validate-blocks <file> <mainnet|testnet4|signet|regtest>`: the file holds one block a line, in hexadecimal, as a
//! node gives them with `getblock <hash> 0`.

use std::fs::File;
use std::io::{BufReader, Write};
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod lines;
#[path = "../shared/networks.rs"]
mod networks;
use counted::counted;
use lines::validate;
use networks::network_called;

fn main() -> ExitCode {
    command::run(|words| {
        let [file, network] = words else {
            return Err("usage: validate-blocks <file of blocks> <network>".into());
        };
        let (_, parameters) = network_called(network)?;
        let blocks = File::open(file).map_err(|error| format!("{file}: {error}"))?;
        let chain = validate(BufReader::new(blocks), parameters)
            .map_err(|error| format!("{file}: {error}"))?;
        let coins = chain.coins.coin_count();
        writeln!(
            command::screen(),
            "valid up to block {}, {} unspent",
            chain.height,
            counted(coins, "coin")
        )?;
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
#[path = "../shared/command_tests.rs"]
mod command_tests;
#[cfg(test)]
mod tests;
