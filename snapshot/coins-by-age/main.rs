//! Tells how much of what exists has not moved for a day, a year, ten years. The recipe is in `ages.rs`.
//!
//! `coins-by-age <snapshot> [answer of the node] [age in blocks]…`. There are 144 blocks in a day, 52,560 in a year. The answer is what your
//! node said when it wrote the snapshot, with `dumptxoutset utxo.dat latest > utxo.json`: it has the height, that the file does not say.

use std::error::Error;
use std::fs::File;
use std::path::Path;
use std::process::ExitCode;

mod ages;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/trusted.rs"]
mod trusted;
use counted::counted;

use ages::{Ages, Part};
use bitcoin2050_primitives::SerializedAmount;
use trusted::NodeAnswer;

/// A day, a month, then one, two, five and ten years.
const USUAL_AGES_BLOCKS: [u32; 6] = [144, 4_380, 52_560, 105_120, 262_800, 525_600];

const USAGE: &str = "usage: coins-by-age <snapshot> [answer of the node] [age in blocks]…";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    if words.first().is_some_and(|first| first == "--help" || first == "-h") {
        return command::say(USAGE);
    }
    let [snapshot, asked @ ..] = words.as_slice() else {
        return Err(USAGE.into());
    };
    // An age is a number, and an answer is a file.
    let (answer, asked) = match asked {
        [file, asked @ ..] if file.parse::<u64>().is_err() => {
            (Some(NodeAnswer::from_file(Path::new(file))?), asked)
        }
        asked => (None, asked),
    };
    let blocks_in =
        |text: &String| text.parse().map_err(|_| format!("{text}: give a whole number of blocks"));
    let mut asked: Vec<u32> = asked.iter().map(blocks_in).collect::<Result<_, _>>()?;
    if asked.is_empty() {
        asked = USUAL_AGES_BLOCKS.to_vec();
    }
    let file = File::open(snapshot).map_err(|error| format!("{snapshot}: {error}"))?;
    let ages = Ages::read(file, answer.as_ref()).map_err(|error| format!("{snapshot}: {error}"))?;
    let or_after = if ages.known_height.is_some() { "" } else { " or just after" };
    command::say(format!("at block {}{or_after}: {}", ages.height(), shown(ages.everything)?))?;
    for age_blocks in asked {
        let part = ages.still_for(age_blocks);
        let percent = 100.0 * part.sats as f64 / ages.everything.sats.max(1) as f64;
        command::say(format!(
            "{} or more: {}, {percent:.1} %",
            counted(age_blocks, "block"),
            shown(part)?
        ))?;
    }
    Ok(())
}

fn shown(part: Part) -> Result<String, Box<dyn Error>> {
    Ok(format!("{}, {}", counted(part.coin_count, "coin"), SerializedAmount(part.sats.try_into()?)))
}

#[cfg(test)]
#[path = "../shared/false_file.rs"]
mod false_file;
#[cfg(test)]
mod tests;
