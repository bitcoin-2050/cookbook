//! Checks the yearly count of a shop: whatever came in must have gone out, or be on the shelves.
//!
//! `check-stock <shelves> <movements>…`. The shelves have one serial number a line, `lamp-00017`; the movements have `in lamp-00017`
//! or `out lamp-00017`, in any order, in as many files as there are tills and warehouses.

use std::error::Error;
use std::io::Write;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/lists.rs"]
mod lists;
mod stock;
use stock::{Count, count, wrong_things};

fn main() -> ExitCode {
    command::run(check_the_stock)
}

/// Ends with 1 when a product is wrong.
fn check_the_stock(words: &[&str]) -> Result<ExitCode, Box<dyn Error>> {
    let [shelves, movements @ ..] = words else {
        return Err("usage: check-stock <shelves> <movements>…".into());
    };
    let stock = count(shelves, movements).map_err(|error| error.to_string())?;
    // The exports of the night failed together: that is no answer.
    if stock.is_empty() {
        return Err("every file is empty: nothing was counted".into());
    }
    for (product, count) in &stock {
        writeln!(command::screen(), "{product}: {}", in_words(count))?;
    }
    let wrong = wrong_things(&stock, shelves, movements).map_err(|error| error.to_string())?;
    for (serial, missing) in &wrong {
        let word = if *missing > 0 { "missing" } else { "too many" };
        writeln!(command::screen(), "{word}: {serial}")?;
    }
    Ok(if wrong.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn in_words(count: &Count) -> String {
    let word = if count.is_right() { "right" } else { "WRONG" };
    let Count { came_in, went_out, on_shelves, .. } = count;
    format!("{word}, {came_in} in, {went_out} out, {on_shelves} on the shelves")
}

#[cfg(test)]
mod tests;
