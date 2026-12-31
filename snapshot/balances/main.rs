//! Finds what addresses own in a snapshot of the coins. The recipe is in `balances.rs`.
//!
//! `balances <snapshot> <address>…`

use std::error::Error;
use std::fs::File;
use std::process::ExitCode;

mod balances;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
use counted::counted;

use balances::balances_of;
use bitcoin2050_primitives::SerializedAmount;

const USAGE: &str = "usage: balances <snapshot> <address>…";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    if let ["--help" | "-h", ..] = words.as_slice() {
        return command::say(USAGE);
    }
    let [snapshot, addresses @ ..] = words.as_slice() else {
        return Err(USAGE.into());
    };
    if addresses.is_empty() {
        return Err("give an address or more after the snapshot".into());
    }
    let file = File::open(snapshot).map_err(|error| format!("{snapshot}: {error}"))?;
    for (address, balance) in addresses.iter().zip(balances_of(file, addresses)?) {
        let amount = SerializedAmount(balance.sats.try_into()?);
        command::say(format!("{address}: {amount} in {}", counted(balance.coin_count, "coin")))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../shared/false_file.rs"]
mod false_file;
#[cfg(test)]
mod tests;
