//! Writes the coins of a snapshot as a table for a spreadsheet. The recipe is in `table.rs`.
//!
//! `coins-to-csv <snapshot> <smallest amount, in bitcoins>`, for instance `> coins.csv`

use std::error::Error;
use std::fs::File;
use std::io::{self, BufWriter};
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod table;

use bitcoin2050_primitives::SerializedAmount;
use table::write_table;

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let [snapshot, smallest] = words.as_slice() else {
        return Err("usage: coins-to-csv <snapshot> <smallest amount, in bitcoins>".into());
    };
    let amount: SerializedAmount =
        smallest.parse().map_err(|error| format!("{smallest}: {error}"))?;
    let smallest_sats =
        amount.0.try_into().map_err(|_| format!("{smallest}: give an amount of 0 or more"))?;
    let file = File::open(snapshot).map_err(|error| format!("{snapshot}: {error}"))?;
    write_table(file, smallest_sats, &mut BufWriter::new(io::stdout().lock()))
}

#[cfg(test)]
mod tests;
