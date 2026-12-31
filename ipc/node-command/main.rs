//! Gives any command to a node through its local socket: no port, no password.
//!
//! `node-command <socket of the node> [-wallet=<name>] <command> [arguments…]`, for a node started with `-ipcbind=unix`

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use bitcoin2050_ipc::node_client::NodeConnection;

mod command;
#[path = "../shared/command_line.rs"]
mod command_line;

use command::Command;

/// A node that is well says hello at once. One that is frozen says nothing, and closes nothing.
const PATIENCE_FOR_A_HELLO: Duration = Duration::from_secs(10);
/// Some commands take long: `scantxoutset` reads every coin.
const PATIENCE_FOR_AN_ANSWER: Duration = Duration::from_secs(600);
const USAGE: &str = "give the socket of the node, then a command, such as getblockcount";

fn main() -> ExitCode {
    command_line::ended("node-command", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let [socket, words @ ..] = words.as_slice() else {
        return Err(USAGE.into());
    };
    command_line::print(ask(socket, words)?);
    Ok(())
}

fn ask(socket: &str, words: &[&str]) -> Result<String, Box<dyn Error>> {
    let command = Command::read(words)?;
    let node =
        NodeConnection::connect_within(Path::new(socket), "node-command", PATIENCE_FOR_A_HELLO)
            .map_err(|error| format!("{socket}: {error}"))?;
    let commands = node.make_rpc()?;
    node.set_patience(Some(PATIENCE_FOR_AN_ANSWER));
    command.give_to(&commands)
}

#[cfg(test)]
mod tests;
