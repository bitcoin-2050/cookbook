//! Prints how many coins a snapshot holds, and who owns the most. The recipe is in `owners.rs`.
//!
//! `richest-scripts <snapshot> [how many]`

use std::error::Error;
use std::fs::File;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod owners;
use counted::counted;

use bitcoin2050_primitives::SerializedAmount;
use owners::{name_of, wealth_in};

const USUALLY_SHOWN: usize = 10;

const USAGE: &str = "usage: richest-scripts <snapshot> [how many]";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (snapshot, shown) = match words.as_slice() {
        ["--help" | "-h", ..] => return command::say(USAGE),
        [snapshot] => (snapshot, USUALLY_SHOWN),
        [snapshot, shown] => {
            (snapshot, shown.parse().map_err(|_| format!("{shown}: give a number of owners"))?)
        }
        _ => return Err(USAGE.into()),
    };
    let file = File::open(snapshot).map_err(|error| format!("{snapshot}: {error}"))?;
    let wealth = wealth_in(file).map_err(|error| format!("{snapshot}: {error}"))?;
    command::say(format!(
        "{}, {}",
        counted(wealth.coin_count, "coin"),
        in_bitcoins(wealth.total_sats)?
    ))?;
    for (script, sats) in wealth.owners.iter().take(shown) {
        command::say(format!("{} {}", in_bitcoins(*sats)?, name_of(script, wealth.network)))?;
    }
    Ok(())
}

fn in_bitcoins(sats: u64) -> Result<SerializedAmount, Box<dyn Error>> {
    Ok(SerializedAmount(sats.try_into()?))
}

#[cfg(test)]
#[path = "../shared/false_file.rs"]
mod false_file;
#[cfg(test)]
mod tests;
