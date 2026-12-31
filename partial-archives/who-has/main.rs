//! Tells which peers keep a block, from what each announced.
//!
//! `who-has <height> <announcement>...`: each announcement is the payload of a `feature` message, in hexadecimal, as
//! `blocks-to-keep` prints it.

use std::error::Error;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../shared/command_line.rs"]
mod command_line;
mod peers;

use command_line::print;
use peers::{Answer, asked};

const USAGE: &str = "give the height of the block, then what each peer announced";

fn main() -> ExitCode {
    command_line::ended("who-has", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let [height, announcements @ ..] = words.as_slice() else {
        return Err(USAGE.into());
    };
    let height = height.parse().map_err(|_| format!("{height}: this is not a height"))?;
    let mut has_somebody = false;
    for (peer, payload) in (1..).zip(announcements) {
        let answer = match hex::decode(payload) {
            Ok(payload) => asked(&payload, height),
            Err(error) => Answer::Damaged(error.to_string()),
        };
        has_somebody |= answer == Answer::HasIt;
        print(format_args!("peer {peer}: {answer}"));
    }
    if !has_somebody {
        return Err(format!("none of these peers has the block {height}").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
