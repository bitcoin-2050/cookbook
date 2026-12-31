//! Says each block that comes and each one that goes, from the files of a running node, without asking it anything.
//!
//! `follow-node <folder blocks of the node> <network> [<blocks on top> [<last line that you treated>]]`. It prints `at <height> <hash>`
//! first, where it starts, then `+ <height> <hash>` and `- <height> <hash>`, until you stop it.

use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/network.rs"]
mod network;

mod follower;
use follower::{Follower, News};

const PAUSE: Duration = Duration::from_millis(500);

fn main() -> ExitCode {
    command_line::ended("follow-node", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [folder, network, options @ ..] = arguments.as_slice() else {
        return Err(
            "usage: follow-node <folder `blocks`> <network> [<blocks on top> [<last line>]]".into(),
        );
    };
    let (blocks_on_top, last_treated) = read_options(options)?;
    let magic = network::magic_of(network)?;
    let mut follower = Follower::open(Path::new(folder), magic, blocks_on_top, last_treated)?;

    let mut output = io::stdout().lock();
    if let Some(place) = follower.place() {
        writeln!(output, "{place}")?;
    }
    loop {
        for news in follower.news()? {
            writeln!(output, "{news}")?;
        }
        thread::sleep(PAUSE);
    }
}

/// The last line comes as three words, or as one: a shell cuts it unless it stands between quotes.
fn read_options(options: &[String]) -> Result<(usize, Option<News>), String> {
    let Some((count, last_line)) = options.split_first() else { return Ok((0, None)) };
    let count =
        count.parse().map_err(|_| format!("`{count}` is no number of blocks: 0, 1, 2 or more"))?;
    let last_line = last_line.join(" ");
    let last_treated = if last_line.is_empty() { None } else { Some(last_line.parse()?) };
    Ok((count, last_treated))
}

#[cfg(test)]
mod tests;
