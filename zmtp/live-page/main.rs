//! A web page that shows what a ZeroMQ publisher says, when it says it.
//!
//! `live-page <address of the publisher> <start of a topic> <address of the page>`, such as
//! `live-page 127.0.0.1:5556 orders 127.0.0.1:8081`, with your web server in front.
//!
//! Nothing is encrypted: it refuses the address of another machine, unless `--unprotected` comes first.

use std::error::Error;
use std::net::TcpListener;
use std::process::ExitCode;
use std::thread;

#[path = "../shared/again.rs"]
mod again;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/here.rs"]
mod here;
mod page;
#[path = "../shared/subscriber.rs"]
mod subscriber;

use command_line::{print, warn};
use page::Board;
use subscriber::Counters;

const USAGE: &str =
    "give the address of the publisher, the start of a topic, and the address of the page";
const LARGEST_MESSAGE_BYTES: usize = 64 * 1024;

fn main() -> ExitCode {
    command_line::run("live-page", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    let (words, reach) = here::reach(words);
    let [publisher, topic, page] = words else {
        return Err(USAGE.into());
    };
    let (publisher, page) = (reach.check(publisher)?, reach.check(page)?);
    let listener = TcpListener::bind(page).map_err(|error| format!("{page}: {error}"))?;
    print(format_args!("the page is at http://{}/", listener.local_addr()?));

    let board = Board::default();
    let shown = board.clone();
    thread::spawn(move || page::serve(&listener, &shown));
    let mut counters = Counters::default();
    again::for_ever(publisher, warn, || fill(&board, publisher, topic, &mut counters))
}

/// Puts each message on the board, until the publisher stops. Keep `counters` from one call to the next.
fn fill(
    board: &Board,
    publisher: &str,
    topic: &str,
    counters: &mut Counters,
) -> Result<(), Box<dyn Error>> {
    let mut news = counters.call(publisher, &[topic], LARGEST_MESSAGE_BYTES)?;
    while let Some(message) = news.next_message()? {
        if let Some(lost) = counters.lost_before(&message).in_words("message", "lost") {
            board.add(format!("({lost})"));
        }
        board.add(message.text());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
