//! Tells every program of a machine what just happened, whatever their languages.
//!
//! `publish send <address> <topic>`, such as `publish send 127.0.0.1:5556 orders`, then a message a line
//! `publish listen <address> <start of a topic>` prints them, on as many screens as you like
//!
//! Nothing is encrypted: both refuse the address of another machine, unless `--unprotected` comes first.

use std::error::Error;
use std::io::{self, BufRead, stdin};
use std::net::TcpListener;
use std::process::ExitCode;

#[path = "../shared/again.rs"]
mod again;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/here.rs"]
mod here;
#[path = "../shared/publisher.rs"]
mod publisher;
#[path = "../shared/subscriber.rs"]
mod subscriber;

use command_line::{note, show, warn};
use publisher::{LARGEST_MESSAGE_BYTES, Publisher};
use subscriber::Counters;

const USAGE: &str = "give send <address> <topic>, or listen <address> <start of a topic>";

fn main() -> ExitCode {
    command_line::run("publish", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    let (words, reach) = here::reach(words);
    match words {
        ["send", address, topic] => send(reach.check(address)?, topic),
        ["listen", address, topic] => {
            let address = reach.check(address)?;
            let mut counters = Counters::default();
            again::for_ever(address, warn, || listen(address, topic, &mut counters, show))
        }
        _ => Err(USAGE.into()),
    }
}

fn send(address: &str, topic: &str) -> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    let publisher = Publisher::open(listener);
    let ended = say_each_line(&publisher, topic, stdin().lock());
    publisher.finish();
    match ended? {
        0 => Ok(()),
        1 => Err("one message was not sent".into()),
        count => Err(format!("{count} messages were not sent").into()),
    }
}

/// Gives how many did not leave: the others do not wait for them, and a script that sends lines learns it at the end. A message is any bytes: a line
/// that is not in UTF-8 leaves like the others.
fn say_each_line(publisher: &Publisher, topic: &str, lines: impl BufRead) -> io::Result<usize> {
    let mut not_sent = 0;
    for line in lines.split(b'\n') {
        let line = line?;
        let message = line.strip_suffix(b"\r").unwrap_or(&line); // Windows ends its lines so
        match publisher.publish(topic, message) {
            Ok(1) => note("one program heard it"),
            Ok(count) => note(format_args!("{count} programs heard it")),
            Err(error) => {
                not_sent += 1;
                warn(format_args!("not sent: {error}"));
            }
        }
    }
    Ok(not_sent)
}

/// Gives a line to `see` for each message, until the publisher stops. Keep `counters` from one call to the next.
fn listen(
    address: &str,
    topic: &str,
    counters: &mut Counters,
    mut see: impl FnMut(String),
) -> Result<(), Box<dyn Error>> {
    let mut news = counters.call(address, &[topic], LARGEST_MESSAGE_BYTES)?;
    while let Some(message) = news.next_message()? {
        if let Some(lost) = counters.lost_before(&message).in_words("message", "lost") {
            see(format!("({lost})"));
        }
        see(message.text());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
