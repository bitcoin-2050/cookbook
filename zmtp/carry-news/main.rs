//! Carries what a ZeroMQ publisher says to another machine, where any ZeroMQ program can listen as if the publisher were there.
//!
//! `carry-news try`: a shop, a workshop, and somebody who holds the cable between them
//! `carry-news new-key <folder> <machine>`: once for each machine that will listen
//! `carry-news give <address> <folder of the keys> <address of the publisher>`: beside the publisher
//! `carry-news take <address> <key> <start of a topic> <address to publish at>`: on the other machine

extern crate alloc;

use std::error::Error;
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

#[path = "../shared/again.rs"]
mod again;
mod carry;
#[path = "../shared/command_line.rs"]
mod command_line;
mod demo;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/here.rs"]
mod here;
#[path = "../shared/intruder.rs"]
mod intruder;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/link.rs"]
mod link;
#[path = "../shared/publisher.rs"]
mod publisher;
#[path = "../shared/recent.rs"]
mod recent;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/session.rs"]
mod session;
#[path = "../shared/subscriber.rs"]
mod subscriber;

use command_line::{print, warn};
use link::{listen_on, new_key_for};
use publisher::Publisher;

const USAGE: &str = "give try, or new-key <folder> <machine>, or give <address> <folder of the keys> \
                     <address of the publisher>, or take <address> <key> <start of a topic> <address to publish at>";

fn main() -> ExitCode {
    command_line::run("carry-news", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    let (words, reach) = here::reach(words);
    let line = carry::line(Arc::new(warn));
    match words {
        ["try"] => demo::play()?.iter().for_each(print),
        ["new-key", folder, machine] => print(new_key_for(folder, machine)?),
        ["give", address, keys, publisher] => {
            let keys = Path::new(keys);
            // Between the publisher and us, nothing is sealed: it is on this machine.
            carry::give(&line, &listen_on(address, keys)?, keys, reach.check(publisher)?)?;
        }
        ["take", address, key, topic, here] => {
            let here = reach.check(here)?;
            let door = TcpListener::bind(here).map_err(|error| format!("{here}: {error}"))?;
            // It says what the other publisher says, and knows no start of it yet.
            let publisher = Publisher::open_as(door, b"");
            let mut followed = carry::Followed::default();
            again::for_ever(address, warn, || {
                carry::take(&line, address, Path::new(key), topic, &mut followed, &publisher)
            })
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
