//! Runs a command of yours at each new block, and when the node goes away or comes back.
//!
//! `run-on-block <socket of the node> <command> [arguments…]`, for a node started with `-ipcbind=unix`. The command is given, after its own
//! arguments: `up` or `block`, then the height and the hash of the last block; or `down`, then the reason.

use std::error::Error;
use std::path::Path;
use std::process::{Command, ExitCode};

mod blocks;
#[path = "../shared/command_line.rs"]
mod command_line;

use blocks::{News, watch};
use command_line::warn;

const USAGE: &str = "give the socket of the node, then your command and its arguments";

fn main() -> ExitCode {
    command_line::ended("run-on-block", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let [socket, command, arguments @ ..] = words.as_slice() else {
        return Err(USAGE.into());
    };
    watch(Path::new(socket), |news| run_command(command, arguments, news))
}

/// The next block waits until the command has finished: have it start what is long in the background.
fn run_command(command: &str, arguments: &[String], news: &News) {
    let told = match news {
        News::Up { height, hash } => vec!["up".to_owned(), height.to_string(), hash.clone()],
        News::Block { height, hash } => vec!["block".to_owned(), height.to_string(), hash.clone()],
        News::Down { reason } => vec!["down".to_owned(), reason.clone()],
    };
    match Command::new(command).args(arguments).args(told).status() {
        Ok(status) if status.success() => {}
        Ok(status) => warn(format_args!("{command}: {status}")),
        Err(error) => warn(format_args!("{command}: {error}")),
    }
}

#[cfg(test)]
mod tests;
