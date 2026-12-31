//! The points of a shop's customers, counted once a day. The recipe is in `points.rs`.
//!
//! `loyalty-points <folder> close <file>` each evening, with lines like `ada +120` and `ada -50`; then `show`, `top 10` for the ten who have the
//! most, or `take-back`. `count-again` when the disk has lost something.

use std::error::Error;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod points;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
use counted::one_or_many;

use points::{Balance, Points};

const USAGE: &str =
    "usage: loyalty-points <folder> close <file> | take-back | show | top <count> | count-again";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (folder, order) = words.split_first().ok_or(USAGE)?;
    let in_folder = |error: Box<dyn Error>| format!("{folder}: {error}");
    let open = || Points::open(Path::new(folder)).map_err(in_folder);
    match order {
        ["close", file] => {
            let lines = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
            let mut points = Points::open_or_make(Path::new(folder)).map_err(in_folder)?;
            let day = points.close(&lines).map_err(|error| format!("{file}, {error}"))?;
            command::say(format!("day {day} is closed"))
        }
        ["take-back"] => command::say(format!("day {} is open again", open()?.take_back()?)),
        ["show"] => say_each(open()?.balances()?),
        ["top", count] => {
            let count = customers_in(count)?;
            say_each(open()?.top(count)?)
        }
        ["count-again"] => {
            let points = Points::count_again(Path::new(folder)).map_err(in_folder)?;
            command::say(format!("counted again, up to day {}", points.last_day()))
        }
        _ => Err(USAGE.into()),
    }
}

fn customers_in(count: &str) -> Result<usize, String> {
    let customers = count.parse::<NonZeroUsize>().map(NonZeroUsize::get);
    customers.map_err(|_| format!("{count}: give a number of customers, from 1"))
}

fn say_each(customers: impl IntoIterator<Item = (String, Balance)>) -> Result<(), Box<dyn Error>> {
    customers.into_iter().try_for_each(|(customer, Balance { points, first_end })| {
        let points = one_or_many(points, "point, that ends", "points, the first end");
        command::say(format!("{customer}: {points} with day {first_end}"))
    })
}

#[cfg(test)]
mod tests;
