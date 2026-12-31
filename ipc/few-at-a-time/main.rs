//! Runs a command when there is a place for it: three videos at a time, one backup, and the others wait their turn.
//!
//! `few-at-a-time serve <socket> <name>=<places>…` gives the places, `few-at-a-time run <socket> <name> <command> [arguments…]` waits
//! for one, and `few-at-a-time look <socket>` says how many are taken.

use std::error::Error;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitCode, ExitStatus};
use std::time::Duration;

#[path = "../shared/command_line.rs"]
mod command_line;
mod places;
#[path = "../shared/socket.rs"]
mod socket;

use command_line::print;
use places::{Places, look, take};
use socket::{Caller, in_words, open_door};

const USAGE: &str =
    "give serve <socket> <name>=<places>…, or run <socket> <name> <command>…, or look <socket>";
const PATIENCE: Duration = Duration::from_secs(10);
/// As a shell says it of a command that a signal stopped.
const STOPPED_BY_A_SIGNAL: i32 = 128;

fn main() -> ExitCode {
    let mut code = ExitCode::SUCCESS;
    match command_line::ended("few-at-a-time", run(&mut code)) {
        ExitCode::SUCCESS => code,
        failed => failed,
    }
}

fn run(code: &mut ExitCode) -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["serve", socket, places @ ..] => {
            // The door last: a word that is wrong leaves no socket behind.
            let places = Places::of(places)?;
            places.serve(&open_door(Path::new(socket))?)
        }
        ["run", socket, name, command, arguments @ ..] => {
            let place = take(Path::new(socket), name)?;
            let ended = Command::new(command).args(arguments).status();
            let ended = ended.map_err(|error| format!("{command}: {error}"))?;
            drop(place); // it is free for the next one
            *code = code_of(ended);
        }
        ["look", socket] => {
            let caller = Caller::new(Path::new(socket), Some(PATIENCE))?;
            print(look(&caller).map_err(in_words)?);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// That of the command, so that a script sees no difference.
fn code_of(ended: ExitStatus) -> ExitCode {
    let signal = ended.signal().map(|signal| STOPPED_BY_A_SIGNAL + signal);
    let code = ended.code().or(signal).and_then(|code| u8::try_from(code).ok());
    ExitCode::from(code.unwrap_or(1))
}

#[cfg(test)]
mod tests;
