//! Loads a catalogue of millions of parts from a CSV file, and finds one at once. The recipe is in `catalogue.rs`.
//!
//! `load-parts load <file.csv> <folder>`, `find <folder> <reference>`, `export <folder>`. `load-parts example <file.csv> <count>`
//! draws a catalogue to try.

use std::error::Error;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

mod catalogue;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
use counted::counted;

use catalogue::{Catalogue, Part, SmallerList, load};

const USAGE: &str = "usage: load-parts load [--smaller] <file.csv> <folder> | find <folder> <reference> | export <folder> | \
                     example <file.csv> <count>";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["load", file, folder] => load_file(file, folder, SmallerList::Refused),
        ["load", "--smaller", file, folder] => load_file(file, folder, SmallerList::Taken),
        ["find", folder, reference] => {
            let part = open(folder)?.find(reference)?;
            let part = part.ok_or_else(|| format!("{reference}: no such part"))?;
            command::say(line_of(&part))
        }
        ["export", folder] => {
            let mut output = BufWriter::new(io::stdout().lock());
            let mut outcome = Ok(());
            open(folder)?.each(|part| {
                if outcome.is_ok() {
                    outcome = writeln!(output, "{}", line_of(&part));
                }
            })?;
            outcome?;
            Ok(output.flush()?)
        }
        ["example", file, count] => {
            let count = count.parse().map_err(|_| format!("{count}: give a number of parts"))?;
            write_example(file, count).map_err(|error| format!("{file}: {error}").into())
        }
        _ => Err(USAGE.into()),
    }
}

fn load_file(file: &str, folder: &str, smaller_list: SmallerList) -> Result<(), Box<dyn Error>> {
    let lines = File::open(file).map_err(|error| format!("{file}: {error}"))?;
    let count = load(BufReader::new(lines), Path::new(folder), smaller_list)
        .map_err(|error| format!("{file}: {error}. {folder} is as it was"))?;
    command::say(format!("{folder}: {}", counted(count, "part")))
}

fn open(folder: &str) -> Result<Catalogue, String> {
    Catalogue::open(Path::new(folder)).map_err(|error| format!("{folder}: {error}"))
}

fn line_of(part: &Part) -> String {
    format!("{},{},{}", part.reference, part.cents, part.name)
}

/// Stands for the file of your supplier: references in order, prices and names.
fn write_example(file: &str, count: u32) -> io::Result<()> {
    const KINDS: [&str; 5] = ["Oil filter", "Brake pad", "Joint, 12 mm", "Spark plug", "Fan belt"];
    let mut lines = BufWriter::new(File::create_new(file)?);
    for (number, kind) in (0..count).zip(KINDS.iter().cycle()) {
        let cents = 100 + number.wrapping_mul(7_919) % 20_000;
        writeln!(lines, "P-{number:07},{cents},{kind}, type {}", number % 997)?;
    }
    lines.flush()
}

#[cfg(test)]
mod tests;
