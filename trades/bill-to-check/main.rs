//! bill-to-check: a bill of electricity that the customer checks alone, since the meter signed it and not the company.
//!
//! bill-to-check                                 plays two meters, three months, and everybody who would like another bill
//! bill-to-check new-meter <memory>              at the factory: a key that stays in the meter, and one to print on it
//! bill-to-check close <memory> <meter> <month> <first index> <quarters.txt> <statement>       in the meter, each month
//! bill-to-check price <statement> <prices.txt> <bill>                                         at the office
//! bill-to-check check <key of the meter> <prices.txt> <bill> [the bill before]                at the customer's

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

mod bill;
#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/key_folder.rs"]
mod key_folder;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
mod meter;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
use counted::counted;

use bill::{Bill, Month, Tariff, check};
use files::{Readers, read_small, write_new};
use key_folder::Kind;
use keys::read_public_key;
use meter::{MOST_BILL_BYTES, Meter};

const USAGE: &str = "usage: bill-to-check
       bill-to-check new-meter <memory>
       bill-to-check close <memory> <meter> <month> <first index> <quarters.txt> <statement>
       bill-to-check price <statement> <prices.txt> <bill>
       bill-to-check check <key of the meter> <prices.txt> <bill> [the bill before]";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-meter", memory] => {
            let key = Meter::make(Path::new(memory))?.public_key_file();
            Ok(format!("{memory}: its key never leaves it\nto print on it: {}", key.display()))
        }
        ["close", memory, meter, month, first, quarters, statement] => {
            let first = first.parse().map_err(|_| format!("{first}: an index in watt-hours"))?;
            let text =
                fs::read_to_string(quarters).map_err(|error| format!("{quarters}: {error}"))?;
            let numbers: Result<Vec<u32>, _> = text.split_whitespace().map(str::parse).collect();
            let numbers =
                numbers.map_err(|_| format!("{quarters}: a quarter of an hour is no number"))?;
            if !text.ends_with('\n') {
                // A number that has lost its last digit is a number too, and a month is closed once.
                let why = "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line";
                return Err(format!("{quarters}: {why}").into());
            }
            let month = Month::new(meter, month, first, numbers)?;
            let (bill, kind) = Meter::at(Path::new(memory)).close(&month)?;
            write_text(statement, &bill.text())?;
            let left = match kind {
                Some(Kind::Short { left }) => {
                    format!(", {} left", counted(left, "short signature"))
                }
                Some(Kind::Long(why)) => format!(", a long signature: {why}"),
                None => ", as it was closed the first time".to_owned(),
            };
            Ok(format!("{}: {} bytes signed{left}", month.name, bill.signature.len()))
        }
        ["price", statement, prices, path] => {
            let mut bill = read_bill(statement)?;
            bill.price = read_prices(prices)?.price_of(&bill.month);
            write_text(path, &bill.text())?;
            Ok(format!("{path}: {} euros", bill.price))
        }
        ["check", key, prices, path, ref before @ ..] if before.len() < 2 => {
            let bill = read_bill(path)?;
            let before = before.first().map(|before| read_bill(before)).transpose()?;
            let key = read_public_key(Path::new(key))?;
            check(&bill, &key, &read_prices(prices)?, before.as_ref())?;
            Ok(told(&bill))
        }
        _ => Err(USAGE.into()),
    }
}

fn read_prices(path: &str) -> Result<Tariff, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    Tariff::read(&text).map_err(|why| format!("{path}: {why}"))
}

fn read_bill(path: &str) -> Result<Bill, String> {
    let bytes = read_small(Path::new(path), MOST_BILL_BYTES)?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{path}: this is no text"))?;
    Bill::read(&text).map_err(|why| format!("{path}: {why}"))
}

fn write_text(path: &str, text: &str) -> Result<(), String> {
    write_new(Path::new(path), Readers::Everybody, |file| file.write_all(text.as_bytes()))
}

fn told(bill: &Bill) -> String {
    let Month { meter, name, from_wh, to_wh, .. } = &bill.month;
    let kwh = (to_wh - from_wh) / 1_000;
    format!(
        "{name}: {kwh} kWh and {} euros, as {meter} counted and as your contract says",
        bill.price
    )
}
