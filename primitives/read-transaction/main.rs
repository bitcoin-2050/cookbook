//! Prints a transaction: its identifier, its size, what it spends and whom it pays.
//!
//! `read-transaction <transaction in hexadecimal, or a file that holds it> [mainnet|testnet|regtest]`

use std::fs;
use std::io::Write;
use std::process::ExitCode;

use bitcoin2050_primitives::address::AddressPrefixes;

#[path = "../shared/command.rs"]
mod command;
mod reading;
use reading::read_transaction;

/// The shortest transaction has 60 bytes. No name of a file is that long, and made of these letters alone.
const SHORTEST_TRANSACTION_LETTERS: usize = 120;

fn main() -> ExitCode {
    command::run(|words| {
        let (given, network) = match words {
            [given] => (given, "mainnet"),
            [given, network] => (given, *network),
            _ => {
                return Err("usage: read-transaction <transaction or file> \
                            [mainnet|testnet|regtest]"
                    .into());
            }
        };
        let (name, text) = text_of(given)?;
        let reading = read_transaction(&text, &prefixes_of(network)?);
        let reading = reading.map_err(|error| format!("{name}: {error}"))?;
        write!(command::screen(), "{reading}")?;
        Ok(ExitCode::SUCCESS)
    })
}

fn prefixes_of(network: &str) -> Result<AddressPrefixes, String> {
    match network {
        "mainnet" => Ok(AddressPrefixes::MAINNET),
        "testnet" => Ok(AddressPrefixes::TEST_CHAINS), // testnet4 and signet
        "regtest" => Ok(AddressPrefixes::REGTEST),
        other => Err(format!("no network is called {other}")),
    }
}

/// The hexadecimal, and what to call it in an error. A long transaction does not fit in a command: a file holds it.
fn text_of(given: &str) -> Result<(String, String), String> {
    let is_digits = given.bytes().all(|letter| letter.is_ascii_hexdigit());
    if is_digits && given.len() >= SHORTEST_TRANSACTION_LETTERS {
        return Ok((format!("{}…", &given[..16]), given.to_owned()));
    }
    let text = fs::read_to_string(given).map_err(|error| format!("{given}: {error}"))?;
    Ok((given.to_owned(), text))
}

#[cfg(test)]
mod tests;
