//! Writes a table of a million rows straight to a compressed file, then reads it back a row at a time to add up a column.
//!
//! `export-table <orders.csv.zst>`. Neither side ever holds the table in memory.

use std::fs::{self, File};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
mod table;
use counted::counted;

use command::{run, say};
use new_file::NewFile;
use table::{Order, export, total};

const ROWS: u64 = 1_000_000;

const USAGE: &str = "usage: export-table <orders.csv.zst>";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let [path] = arguments else {
            return Err(USAGE.into());
        };
        let path = Path::new(path);
        let orders = (0..ROWS).map(order_from_the_database);
        export(orders, NewFile::create(path)?)?.keep()?;
        say(format!("{}: {} bytes for {ROWS} rows", path.display(), fs::metadata(path)?.len()));

        let (rows, cents) = total(File::open(path)?)?;
        say(format!("{}, {}.{:02} in all", counted(rows, "row"), cents / 100, cents % 100));
        Ok(())
    })
}

/// Stands for a row that your database gives.
fn order_from_the_database(number: u64) -> Order {
    let scrambled = number.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let city = ["Lyon", "Lille", "Nantes", "Rennes", "Bordeaux"][(scrambled >> 20) as usize % 5];
    Order { number, city: city.to_owned(), cents: scrambled % 100_000 }
}

#[cfg(test)]
mod tests;
