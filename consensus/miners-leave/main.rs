//! Shows how long each block takes when miners leave, or come, until the difficulty has followed.
//!
//! `miners-leave <bits of the last block, in hexadecimal> <percentage of the miners that stay>`. Above 100, miners come.

use std::error::Error;
use std::io::{self, Write};
use std::process::ExitCode;

use bitcoin2050_consensus::difficulty_of;

#[path = "../shared/command_line.rs"]
mod command_line;

mod simulation;
use simulation::{Period, simulate};

const MINUTE: f64 = 60.0;

fn main() -> ExitCode {
    command_line::ended("miners-leave", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [bits, percentage] = arguments.as_slice() else {
        return Err("usage: miners-leave <bits> <percentage that stays>".into());
    };
    let not_bits = |_| format!("`{bits}` is not a difficulty: it is like 17021369");
    let not_a_percentage = |_| format!("`{percentage}` is not a percentage");
    let bits = u32::from_str_radix(bits, 16).map_err(not_bits)?;
    let percentage = percentage.trim_end_matches('%').parse().map_err(not_a_percentage)?;

    let periods = simulate(bits, percentage)?;
    let mut output = io::stdout().lock();
    writeln!(
        output,
        "{:>11} {:>10} {:>11} {:>11}",
        "after block", "difficulty", "a block", "it lasts"
    )?;
    for period in &periods {
        writeln!(output, "{}", line_of(period))?;
    }
    if periods.last().is_some_and(|last| !last.is_as_usual()) {
        writeln!(output, "the difficulty cannot follow any further: blocks stay so")?;
    }
    Ok(())
}

fn line_of(period: &Period) -> String {
    format!(
        "{:>11} {:>10} {:>7.1} min {:>6.1} days",
        period.first_height,
        short(difficulty_of(period.bits)),
        period.seconds_per_block / MINUTE,
        period.days()
    )
}

/// `135.59 T`, as sites show it.
fn short(difficulty: f64) -> String {
    let units = [(1e18, " E"), (1e15, " P"), (1e12, " T"), (1e9, " G"), (1e6, " M"), (1e3, " k")];
    if difficulty >= 1e21 {
        return format!("{difficulty:.2e}"); // no network was ever there
    }
    let unit = units.into_iter().find(|(size, _)| difficulty >= *size);
    let (size, name) = unit.unwrap_or((1.0, ""));
    format!("{:.2}{name}", difficulty / size)
}

#[cfg(test)]
mod tests;
