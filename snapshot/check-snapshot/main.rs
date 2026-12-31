//! Checks a snapshot of the coins before you trust it. The recipe is in `check.rs`.
//!
//! `check-snapshot <snapshot> <answer>`: what your node said when it wrote it, with `dumptxoutset utxo.dat latest > utxo.json`.
//! `check-snapshot <snapshot>` alone is for the few blocks that every node knows, 935,000 for example.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

mod check;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[path = "../shared/trusted.rs"]
mod trusted;
use counted::counted;

use check::check;
use trusted::{NodeAnswer, name_of};

const USAGE: &str = "usage: check-snapshot <snapshot> [answer of the node]";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (snapshot, answer) = match words.as_slice() {
        ["--help" | "-h", ..] => return command::say(USAGE),
        [snapshot] => (snapshot, None),
        [snapshot, answer] => (snapshot, Some(NodeAnswer::from_file(Path::new(answer))?)),
        _ => return Err(USAGE.into()),
    };
    let verified = check(Path::new(snapshot), answer.as_ref())
        .map_err(|error| format!("{snapshot}: {error}"))?;
    let network = name_of(verified.network);
    command::say(format!("{} of {network}, all true", counted(verified.coin_count, "coin")))
}

#[cfg(test)]
mod tests;
