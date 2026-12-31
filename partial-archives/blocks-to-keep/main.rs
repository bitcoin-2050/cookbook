//! Chooses which old blocks a node keeps, for the room that it has, and what it tells its peers.
//!
//! `blocks-to-keep <gigabytes> <height of the chain> [class]`. Without a class it draws one: write it down, and give it the
//! next times. A node keeps the same class for ever.

use std::error::Error;
use std::process::ExitCode;
use std::str::FromStr;

#[path = "../shared/command_line.rs"]
mod command_line;
mod my_blocks;

use bitcoin2050_primitives::hex;
use command_line::print;
use my_blocks::{LAST_BLOCKS, announcement_of, classes_for, kept};

const USAGE: &str =
    "give the gigabytes that you have, the height of the chain, and your class if you have one";

fn main() -> ExitCode {
    command_line::ended("blocks-to-keep", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let (gigabytes, height, class) = match words.as_slice() {
        [gigabytes, height] => (gigabytes, height, None),
        [gigabytes, height, class] => (gigabytes, height, Some(number_in(class)?)),
        _ => return Err(USAGE.into()),
    };
    let height = number_in(height)?;
    let mine = classes_for(number_in(gigabytes)?, class)?;
    for class in mine.kept() {
        print(format_args!("class {class} of {}", mine.class_count()));
    }
    for range in kept(&mine, height) {
        print(format_args!("{} to {}", range.start(), range.end()));
    }
    print(format_args!("{} to {height}: the last blocks", height.saturating_sub(LAST_BLOCKS - 1)));
    let payload = hex::encode(&announcement_of(&mine)?);
    print(format_args!("to send in a `feature` message: {payload}"));
    Ok(())
}

fn number_in<Number: FromStr>(text: &str) -> Result<Number, String> {
    text.parse().map_err(|_| format!("{text}: this is not a number that fits here"))
}

#[cfg(test)]
mod tests;
