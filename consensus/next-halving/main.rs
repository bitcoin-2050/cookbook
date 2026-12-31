//! Tells how many bitcoins exist after a block, what the next one creates, and when that is cut in half.
//!
//! `next-halving <height>`: the height of the last block.

use std::error::Error;
use std::io::Write;
use std::process::ExitCode;

use bitcoin2050_primitives::SerializedAmount;

#[path = "../shared/command_line.rs"]
mod command_line;

#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod halving;
use counted::counted;
use halving::{created_after, created_up_to, next_halving};

const USAGE: &str = "usage: next-halving <height of the last block>";

fn main() -> ExitCode {
    command_line::ended("next-halving", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [height] = arguments.as_slice() else {
        return Err(USAGE.into());
    };
    let height = height.parse().map_err(|_| format!("`{height}` is not a height. {USAGE}"))?;
    Ok(write!(command_line::screen(), "{}", sentences(height)?)?)
}

fn sentences(height: u32) -> Result<String, Box<dyn Error>> {
    let (total, next) = (in_bitcoins(created_up_to(height))?, in_bitcoins(created_after(height))?);
    let next_block = u64::from(height) + 1;
    let cut = match next_halving(height) {
        Some(halving) => format!(
            "it is cut in half at block {}, in {}: about {}",
            halving.height,
            counted(halving.blocks_left, "block"),
            counted(halving.days_left, "day")
        ),
        None => "nothing is left to cut".to_owned(),
    };
    Ok(format!(
        "{total} bitcoins were created up to block {height}\nblock {next_block} creates {next}\n{cut}\n"
    ))
}

fn in_bitcoins(satoshis: u64) -> Result<String, Box<dyn Error>> {
    Ok(SerializedAmount(satoshis.try_into()?).to_decimal())
}

#[cfg(test)]
mod tests;
