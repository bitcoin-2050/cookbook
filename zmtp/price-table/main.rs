//! The same table in every shop: somebody saves the file of the office, and each shop has it a second later.
//!
//! `price-table try`: an office, a shop, and somebody who holds the cable between them
//! `price-table new-key <folder> <shop>`: once for each shop
//! `price-table serve <address> <folder of the keys> <prices.csv>`: in the office
//! `price-table follow <address> <key> <prices.csv>`: in a shop, that keeps its own file

extern crate alloc;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

#[path = "../shared/again.rs"]
mod again;
#[path = "../shared/command_line.rs"]
mod command_line;
mod demo;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/intruder.rs"]
mod intruder;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/link.rs"]
mod link;
mod office;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/session.rs"]
mod session;
mod shop;
mod table;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use command_line::{note, print, warn};
use link::{listen_on, new_key_for};
use shop::Copy;

const USAGE: &str = "give try, or new-key <folder> <shop>, or serve <address> <folder of the keys> <prices.csv>, \
                     or follow <address> <key> <prices.csv>";

fn main() -> ExitCode {
    command_line::run("price-table", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["try"] => demo::play()?.iter().for_each(print),
        ["new-key", folder, shop] => print(new_key_for(folder, shop)?),
        ["serve", address, keys, file] => {
            let keys = Path::new(keys);
            let line = office::line(Arc::new(note));
            office::serve(&line, &listen_on(address, keys)?, keys, Path::new(file))?;
        }
        ["follow", address, key, file] => {
            let line = office::line(Arc::new(warn));
            let file = Path::new(file);
            check_that_it_is_a_table(file)?;
            let mut copy = Copy::default();
            again::for_ever(address, warn, || {
                copy.follow(&line, address, Path::new(key), |copy| {
                    copy.write_to(file)?;
                    let (changes, count) = (copy.changes, copy.prices.len());
                    note(format_args!("change {changes}, prices here: {count}"));
                    Ok(())
                })
            })
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// The file of a shop is written over at each change: this one may be something else, named by mistake.
fn check_that_it_is_a_table(file: &Path) -> Result<(), String> {
    if !file.exists() {
        return Ok(());
    }
    let text = std::fs::read_to_string(file).map_err(|error| error.to_string());
    let read = text.and_then(|text| table::read_prices(&text));
    read.map(|_| ()).map_err(|error| {
        format!("{}: it is no table of prices, and would be written over: {error}", file.display())
    })
}

#[cfg(test)]
mod tests;
