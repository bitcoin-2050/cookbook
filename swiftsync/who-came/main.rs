//! Keeps who came each day in a few bits a person, and answers for one day without reading the others.
//!
//! `who-came pack <days> <new file>`, where each line of `days` has the numbers of those who came; then `day <file> <day>`, or
//! `back <file> <day> <other day>` for how many came both times.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
use new_file::write_new;

mod days;
use days::{Days, in_both, pack};
fn main() -> ExitCode {
    command::run(answer)
}

fn answer(words: &[&str]) -> Result<ExitCode, Box<dyn Error>> {
    let said = match words {
        ["pack", days, file] => {
            let text = fs::read_to_string(days).map_err(|error| format!("{days}: {error}"))?;
            let numbers = read_days(&text).map_err(|error| format!("{days}, {error}"))?;
            if numbers.is_empty() {
                return Err(format!("{days}: this file is empty: there is no day to pack").into());
            }
            let packed = pack(&numbers)?;
            write_new(file, &packed)?;
            format!("{file}: {} bytes", packed.len())
        }
        ["day", file, day] => {
            let bytes = read(file)?;
            let numbers = open(file, &bytes)?.numbers_of(number(day)?)?;
            numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
        }
        ["back", file, day, other_day] => {
            let bytes = read(file)?;
            let days = open(file, &bytes)?;
            let first = days.numbers_of(number(day)?)?;
            let back = in_both(&first, &days.numbers_of(number(other_day)?)?);
            format!("{back} of the {} who came on day {day} came on day {other_day}", first.len())
        }
        _ => {
            return Err("usage: who-came pack <days> <new file> | day <file> <day> \
                        | back <file> <day> <other day>"
                .into());
        }
    };
    writeln!(command::screen(), "{said}")?;
    Ok(ExitCode::SUCCESS)
}

/// A line for each day. An empty line is a day when nobody came.
fn read_days(text: &str) -> Result<Vec<Vec<u32>>, String> {
    let read = |(day, line): (usize, &str)| {
        let numbers: Result<_, _> = line.split_whitespace().map(number).collect();
        numbers.map_err(|error| format!("day {day}: {error}"))
    };
    (1..).zip(text.lines()).map(read).collect()
}

fn number(word: &str) -> Result<u32, String> {
    word.parse().map_err(|_| format!("{word} is not a whole number from 0 to {}", u32::MAX))
}

fn read(file: &str) -> Result<Vec<u8>, String> {
    fs::read(file).map_err(|error| format!("{file}: {error}"))
}

fn open<'file>(file: &str, bytes: &'file [u8]) -> Result<Days<'file>, String> {
    Days::open(bytes).map_err(|error| format!("{file}: {error}"))
}

#[cfg(test)]
mod tests;
