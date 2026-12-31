//! Keeps small records compressed with a dictionary, changes the dictionary when the records change, and still opens the old ones.
//!
//! `change-dictionary <folder>`: two years of a shop, whose dictionaries go in the folder
//! `change-dictionary learn <folder> <records>`: a new dictionary from yours, one record a line

use std::fs;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
mod records;

use command::{Outcome, run, say, tell};
use new_file::named;
use records::{Records, learn};

const USAGE: &str = "usage: change-dictionary <folder> | learn <folder> <records>";
/// With fewer, the dictionary holds what a few records say, and little of what the next ones share.
const ENOUGH_RECORDS: usize = 1_000;

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [folder] => two_years(Path::new(folder)),
        [action, folder, records] if action == "learn" => {
            let records = Path::new(records);
            let text = fs::read(records).map_err(|error| named(records, &error))?;
            let lines: Vec<&[u8]> =
                text.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()).collect();
            let dictionary = learn(Path::new(folder), &lines)
                .map_err(|error| format!("{}: {error}", records.display()))?;
            say(format!("{}: new records take this one", dictionary.display()));
            if let Some(advice) = advice_for(lines.len()) {
                tell(format!("{}: {advice}", records.display()));
            }
            Ok(())
        }
        _ => Err(USAGE.into()),
    })
}

fn advice_for(records: usize) -> Option<String> {
    let is_few = records < ENOUGH_RECORDS;
    is_few.then(|| format!("records in it: {records}. Learn again from a thousand or more, that look like those to come"))
}

fn two_years(folder: &Path) -> Outcome {
    learn_from(folder, order_of_2025)?;
    let mut records = Records::open(folder)?;
    let old = records.pack(order_of_2025(5_000).as_bytes())?;
    let before = records.pack(order_of_2026(5_000).as_bytes())?;

    learn_from(folder, order_of_2026)?;
    let mut records = Records::open(folder)?;
    let after = records.pack(order_of_2026(5_000).as_bytes())?;

    say(format!("a record of 2026: {} bytes, then {}", before.len(), after.len()));
    if records.open_record(&old)? != order_of_2025(5_000).as_bytes() {
        return Err("the record of 2025 came back different".into());
    }
    say("the record of 2025 still opens");
    Ok(())
}

fn learn_from(folder: &Path, order: fn(u64) -> String) -> Outcome {
    let orders: Vec<String> = (0..2_000).map(order).collect();
    learn(folder, &orders.iter().map(String::as_bytes).collect::<Vec<_>>())?;
    Ok(())
}

fn order_of_2025(number: u64) -> String {
    let cents = number.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 44;
    format!(r#"{{"order":{number},"state":"paid","cents":{cents},"shop":"Lyon"}}"#)
}

/// The same records a year later: other names, and more of them.
fn order_of_2026(number: u64) -> String {
    let cents = number.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 44;
    let (whole, rest) = (cents / 100, cents % 100);
    format!(
        r#"{{"id":"ord_{number}","amount":{{"currency":"EUR","value":"{whole}.{rest:02}"}},"status":"captured","store":{{"country":"FR","name":"Lyon"}}}}"#
    )
}

#[cfg(test)]
mod tests;
