//! Sends thousands of small JSON messages through a queue that somebody else runs: each is made small with a dictionary that both sides
//! hold, then sealed.
//!
//! `small-messages`: ten thousand orders, and somebody who reads and writes in the queue
//! `small-messages pair <sender line> <receiver line>`: once, the first key of both ends
//! `small-messages learn <messages> <dictionary>`: from yours, one a line
//! `small-messages try <messages> <dictionary>`: what your messages would take

extern crate alloc;

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
mod messages;
#[path = "../shared/new_file.rs"]
mod new_file;
#[path = "../shared/sealed.rs"]
mod sealed;
#[cfg(test)]
#[path = "../shared/session.rs"]
mod session;
use counted::counted;

use command::{run, say, tell};
use demonstration::{Shop, attacks};
use messages::{learn, pair};
use new_file::{NewFile, named};

const USAGE: &str = "usage: small-messages [pair <sender line> <receiver line> | learn <messages> <dictionary> | try <messages> <dictionary>]";

/// With fewer, the dictionary holds what a few messages say, and little of what the next ones share.
const ENOUGH_MESSAGES: usize = 1_000;

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        match arguments {
            [] => attacks()?.iter().for_each(say),
            [action, sender, receiver] if action == "pair" => {
                let (sender, receiver) = (Path::new(sender), Path::new(receiver));
                pair(sender, receiver)?;
                say(format!("{}: it stays with the sender", sender.display()));
                say(format!("{}: carry it to the receiver", receiver.display()));
            }
            [action, messages, dictionary] if action == "learn" => {
                let (bytes, dictionary) = (read(messages)?, Path::new(dictionary));
                let past = lines_of(&bytes);
                let learned = learn(&past)
                    .map_err(|error| format!("{}: {error}", Path::new(messages).display()))?;
                let mut file = NewFile::create(dictionary)?;
                file.write_all(&learned)?;
                file.keep()?;
                say(format!("{}: {} bytes", dictionary.display(), learned.len()));
                if let Some(advice) = advice_for(past.len()) {
                    tell(format!("{}: {advice}", Path::new(messages).display()));
                }
            }
            [action, messages, dictionary] if action == "try" => {
                let messages = read(messages)?;
                let mut shop = Shop::open(&read(dictionary)?)?;
                let (count, before, after) = shop.send_all(&lines_of(&messages))?;
                say(format!(
                    "{}: {before} bytes, {after} once packed and sealed",
                    counted(count, "message")
                ));
            }
            _ => {
                return Err(USAGE.into());
            }
        }
        Ok(())
    })
}

fn advice_for(messages: usize) -> Option<String> {
    let is_few = messages < ENOUGH_MESSAGES;
    is_few.then(|| format!("messages in it: {messages}. Learn again from a thousand or more, that look like those to come"))
}

fn read(path: impl AsRef<Path>) -> Result<Vec<u8>, Box<dyn Error>> {
    let path = path.as_ref();
    Ok(fs::read(path).map_err(|error| named(path, &error))?)
}

fn lines_of(messages: &[u8]) -> Vec<&[u8]> {
    messages.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()).collect()
}

#[cfg(test)]
#[path = "../shared/sealed_tests.rs"]
mod sealed_tests;
#[cfg(test)]
mod tests;
