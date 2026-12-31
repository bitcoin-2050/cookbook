//! Says which identifiers two long lists share, or which are in the first alone. The recipe is in `id_lists.rs`.
//!
//! `shared-ids pack <list.txt> <list.ids>`: whole numbers, one a line, the smallest first, as `sort -n -u` leaves them.
//! `shared-ids both <one.ids> <other.ids>` prints those that are in the two, and `shared-ids first-only` those that the second lacks.
//! `shared-ids example <list.txt> <number>` draws a list to try.

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod id_lists;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;

use counted::counted;
use id_lists::{Place, compare, open, pack_file};

const USAGE: &str = "usage: shared-ids pack <text> <list> | both <list> <list> | first-only <list> <list> | example <text> <number>";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["--help" | "-h", ..] => command::say(USAGE),
        ["pack", text, list] => {
            let count = pack_file(Path::new(text), Path::new(list))?;
            let bytes = fs::metadata(list)?.len();
            let identifiers = counted(count, "identifier");
            command::say(format!("{list}: {identifiers} in {bytes} bytes"))
        }
        [which @ ("both" | "first-only"), first, second] => {
            let wanted = if *which == "both" { Place::Both } else { Place::FirstOnly };
            let count = print_those(wanted, first, second)?;
            eprintln!("{}", counted(count, "identifier"));
            Ok(())
        }
        ["example", text, seed] => {
            let seed = seed.parse().map_err(|_| format!("{seed}: give a whole number"))?;
            let file = File::create_new(text).map_err(|error| format!("{text}: {error}"))?;
            let mut file = BufWriter::new(file);
            for identifier in example_list(seed) {
                writeln!(file, "{identifier}")?;
            }
            Ok(file.flush()?)
        }
        _ => Err(USAGE.into()),
    }
}

/// Gives how many there are.
fn print_those(wanted: Place, first: &str, second: &str) -> Result<u64, Box<dyn Error>> {
    let (first, second) = (open(Path::new(first))?, open(Path::new(second))?);
    let mut output = BufWriter::new(io::stdout().lock());
    let mut count = 0_u64;
    compare(first, second, |place, identifier| {
        if place == wanted {
            count += 1;
            writeln!(output, "{identifier}")?;
        }
        Ok(())
    })?;
    output.flush()?;
    Ok(count)
}

/// Stands for your own: about a million customers out of ten million.
fn example_list(seed: u64) -> impl Iterator<Item = u64> {
    (1..=10_000_000).filter(move |identifier| is_drawn(*identifier, seed))
}

fn is_drawn(identifier: u64, seed: u64) -> bool {
    let mixed = (identifier + (seed << 40)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (mixed ^ (mixed >> 27)).is_multiple_of(10)
}

#[cfg(test)]
mod tests;
