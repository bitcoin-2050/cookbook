//! Keeps the payments of blocks in a small file. The recipe is in `payments.rs`.
//!
//! `payments-file pack <blocks.hex> <file>`: one block a line, in hexadecimal, as a node gives them with `getblock <hash> 0`. Then
//! `payments-file list <file> [mainnet|testnet|regtest]`.

use std::error::Error;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/blocks.rs"]
mod blocks;
#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod payments;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;

use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::{SerializedAmount, hex};
use counted::counted;
use payments::{Payment, payments_of, read_payments, write_payments};

const USAGE: &str =
    "usage: payments-file pack <blocks.hex> <file> | list <file> [mainnet|testnet|regtest]";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["--help" | "-h", ..] => command::say(USAGE),
        ["pack", blocks, path] => {
            let lines = File::open(blocks).map_err(|error| format!("{blocks}: {error}"))?;
            let payments =
                payments_of(BufReader::new(lines)).map_err(|error| format!("{blocks}, {error}"))?;
            let size = write_payments(Path::new(path), &payments)?;
            let payments = counted(payments.len() as u64, "payment");
            command::say(format!("{payments} in {size} bytes"))
        }
        ["list", path] => list(path, "mainnet"),
        ["list", path, network] => list(path, network),
        _ => Err(USAGE.into()),
    }
}

fn list(path: &str, network: &str) -> Result<(), Box<dyn Error>> {
    let prefixes = match network {
        "mainnet" => &AddressPrefixes::MAINNET,
        "testnet" => &AddressPrefixes::TEST_CHAINS,
        "regtest" => &AddressPrefixes::REGTEST,
        other => return Err(format!("{other}: give mainnet, testnet or regtest").into()),
    };
    let reading = read_payments(Path::new(path)).map_err(|error| format!("{path}: {error}"))?;
    let mut output = BufWriter::new(io::stdout().lock());
    for payment in &reading.payments {
        writeln!(output, "{}", line_of(payment, prefixes)?)?;
    }
    output.flush()?;
    match reading.what_is_missing() {
        Some(missing) => Err(format!("{path}: {missing}").into()),
        None => Ok(()),
    }
}

fn line_of(payment: &Payment, network: &AddressPrefixes) -> Result<String, Box<dyn Error>> {
    let receiver = match Destination::of_script(&payment.script) {
        Some(destination) => encode_destination(&destination, network),
        None => format!("the script {}", hex::encode(&payment.script)),
    };
    let amount = SerializedAmount(payment.amount_sats.try_into()?);
    Ok(format!("{amount} to {receiver}"))
}

#[cfg(test)]
mod tests;
