//! A page that says how a node is, for you, and an address that answers 200 or 503, for the service that wakes you up.
//!
//! `node-health <socket of the node> <address to listen on>`, for a node started with `-ipcbind=unix`
//!
//! Nothing is encrypted: it refuses the address of another machine, unless `--unprotected` comes first.

use std::error::Error;
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod health;
#[path = "../shared/here.rs"]
mod here;

const USAGE: &str =
    "give the socket of the node, and the address of the page, such as 127.0.0.1:8080";

fn main() -> ExitCode {
    command_line::ended("node-health", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (words, reach) = here::reach(&words);
    let [socket, address] = words else {
        return Err(USAGE.into());
    };
    let address = reach.check(address)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    let address = listener.local_addr()?;
    command_line::print(format_args!(
        "http://{address}/ for you, http://{address}/health for a program"
    ));
    health::serve(&listener, Path::new(socket))
}

#[cfg(test)]
mod tests;
