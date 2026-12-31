//! One line a day for a spreadsheet: blocks, transactions, bytes, and the fees that people paid.
//!
//! `fees-by-day <folder blocks of the node> <network>`, for instance `> days.csv`.

use std::error::Error;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_block_files::NodeChain;

#[path = "../shared/calendar.rs"]
mod calendar;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/network.rs"]
mod network;
#[path = "../shared/whole_block.rs"]
mod whole_block;
use calendar::date_of;

mod days;
use days::{Day, Table, days_of};

fn main() -> ExitCode {
    command_line::ended("fees-by-day", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [folder, network] = arguments.as_slice() else {
        return Err("usage: fees-by-day <folder `blocks`> <network>".into());
    };
    let magic = network::magic_of(network)?;
    let chain = NodeChain::open(Path::new(folder), magic)?;
    let Table { days, blocks_left } = days_of(&chain)?;

    let mut output = BufWriter::new(io::stdout().lock());
    writeln!(output, "day,blocks,transactions,bytes,fees_sats")?;
    for (number, day) in days {
        let Day { blocks, transactions, bytes, fees_sats } = day;
        writeln!(output, "{},{blocks},{transactions},{bytes},{fees_sats}", date_of(number))?;
    }
    output.flush()?;
    if blocks_left > 0 {
        let blocks = if blocks_left == 1 { "block" } else { "blocks" };
        // Beside the table, that goes in a file.
        let told = format!(
            "fees-by-day: the last {blocks_left} {blocks} will be in the next table: the node has not written yet what they spent\n"
        );
        io::stderr().write_all(told.as_bytes()).ok(); // nobody may be there to read it
    }
    Ok(())
}

#[cfg(test)]
mod tests;
