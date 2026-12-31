//! Prints a line each time a node has a better block to mine: a new block arrived, or the fees went up. When the node restarts, it calls
//! again.
//!
//! `follow-work <socket of the node> [new fees worth a line, in satoshis]`, for a node started with `-ipcbind=unix`

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod work;
use counted::counted;

use command_line::{show, warn};
use work::{Work, follow};

const USAGE: &str =
    "give the socket of the node, and how many satoshis of new fees are worth a line";
const USUAL_FEES_SATS: i64 = 10_000;
const PAUSE_BEFORE_CALLING_AGAIN: Duration = Duration::from_secs(1);

fn main() -> ExitCode {
    command_line::ended("follow-work", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let (socket, fees_sats) = match words.as_slice() {
        [socket] => (socket, USUAL_FEES_SATS),
        [socket, fees] => {
            (socket, fees.parse().map_err(|_| format!("{fees}: this is not a number of satoshis"))?)
        }
        _ => return Err(USAGE.into()),
    };
    let mut is_down = false;
    loop {
        let ended = follow(Path::new(socket), fees_sats, |reason, work, _template| {
            is_down = false;
            let Work { previous_block, transaction_count, fees_sats } = work;
            show(format_args!(
                "{reason}: after {previous_block}, {}, {fees_sats} satoshis",
                counted(*transaction_count, "transaction")
            ));
        });
        // A node that is away for an hour is said once, and not each second.
        if let (Err(error), false) = (ended, is_down) {
            warn(format_args!("{socket}: the node is gone: {error}, calling again"));
            is_down = true;
        }
        thread::sleep(PAUSE_BEFORE_CALLING_AGAIN);
    }
}

#[cfg(test)]
mod tests;
