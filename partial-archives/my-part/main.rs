//! Lets through the lines that are for this machine, and stops those that are for the others.
//!
//! `my-part <share> < list`: the share is `4:0` for the first machine of four, `4:1` for the second one. With `4:0,1`, `4:1,2`, `4:2,3` and
//! `4:3,0`, each line is on two machines.
//! `my-part <share> by-name < list`: for a list that changes, a line stays where it is.

use std::error::Error;
use std::io::{BufRead, stdin};
use std::process::ExitCode;

#[path = "../shared/command_line.rs"]
mod command_line;
mod part;
#[path = "../shared/shares.rs"]
mod shares;

use command_line::print_bytes;
use part::{is_mine_by_name, is_mine_by_place};
use shares::read_share;

const USAGE: &str =
    "give your share, such as 4:0 for the first machine of four, then by-name if the list changes";

fn main() -> ExitCode {
    command_line::ended("my-part", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (share, is_by_name) = match words.as_slice() {
        [share] => (share, false),
        [share, "by-name"] => (share, true),
        _ => return Err(USAGE.into()),
    };
    let share = read_share(share)?;
    for (place, line) in (0..).zip(stdin().lock().split(b'\n')) {
        let line = line?;
        let line = line.strip_suffix(b"\r").unwrap_or(&line); // Windows ends its lines with two letters
        let is_mine = if is_by_name {
            is_mine_by_name(line, &share)
        } else {
            is_mine_by_place(place, &share)
        };
        if is_mine {
            print_bytes(line);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
