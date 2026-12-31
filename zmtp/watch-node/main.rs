//! Prints the blocks and the transactions that a Bitcoin node announces, for days: it calls again when the node restarts or no longer
//! answers, and says how many announcements it missed.
//!
//! `watch-node <address>`, such as 127.0.0.1:28332, for a node started with
//! `-zmqpubhashblock=tcp://127.0.0.1:28332 -zmqpubhashtx=tcp://127.0.0.1:28332`
//!
//! Nothing is encrypted: it refuses the address of another machine, unless `--unprotected` comes first.

use std::error::Error;
use std::process::ExitCode;

#[path = "../shared/again.rs"]
mod again;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/here.rs"]
mod here;
mod node;
#[path = "../shared/subscriber.rs"]
mod subscriber;

use command_line::{show, warn};
use node::follow;
use subscriber::Counters;

const USAGE: &str = "give the address of the node, such as 127.0.0.1:28332";

fn main() -> ExitCode {
    command_line::run("watch-node", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    let (words, reach) = here::reach(words);
    let [address] = words else {
        return Err(USAGE.into());
    };
    let address = reach.check(address)?;
    let mut counters = Counters::default();
    again::for_ever(address, warn, || {
        follow(address, &mut counters, |news| {
            if let Some(missed) = news.missed.in_words("announcement", "missed") {
                show(missed);
            }
            show(format_args!("{} {}", news.topic, news.hash));
        })
    })
}

#[cfg(test)]
mod tests;
