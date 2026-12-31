//! Shows what was spent and what was made between two snapshots of one chain. The recipe is in `moves.rs`.
//!
//! `what-moved <older snapshot> <newer snapshot>`

use std::error::Error;
use std::fs::File;
use std::io::{self, BufWriter};
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod moves;

use moves::{Side, write_moves};

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let [older, newer] = words.as_slice() else {
        return Err("usage: what-moved <older snapshot> <newer snapshot>".into());
    };
    let open = |path: &str| {
        let file = File::open(path).map_err(|error| format!("{path}: {error}"))?;
        Side::open(path, file)
    };
    let (older, newer) = (open(older)?, open(newer)?);
    write_moves(older, newer, &mut BufWriter::new(io::stdout().lock()))
}

#[cfg(test)]
#[path = "../shared/false_file.rs"]
mod false_file;
#[cfg(test)]
mod tests;
