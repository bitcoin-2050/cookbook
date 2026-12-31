//! A Bitcoin of your own, in memory, that answers as a node does: for the tests of a wallet or of a shop.
//!
//! `private-chain [port]`. It answers JSON-RPC on this machine alone, with any user and any password, and forgets everything when it stops.

use std::error::Error;
use std::io::Write;
use std::net::TcpListener;
use std::process::ExitCode;

#[path = "../shared/addresses.rs"]
mod addresses;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../utxo-store/shared/http_message.rs"]
mod http_message;
#[path = "../shared/memory_chain.rs"]
mod memory_chain;
#[path = "../../script/shared/relay.rs"]
mod relay;
#[path = "../shared/waiting.rs"]
mod waiting;

mod in_json;
mod node;
mod policy;
use node::Node;

mod rpc;
use rpc::{PATIENCE, serve};

const USAGE: &str = "usage: private-chain [port]";

fn main() -> ExitCode {
    command_line::ended("private-chain", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let port = match arguments.as_slice() {
        [] => 0, // any one that is free
        [port] => port.parse().map_err(|_| format!("`{port}` is not a port. {USAGE}"))?,
        _ => return Err(USAGE.into()),
    };
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|error| format!("port {port}: {error}"))?;
    writeln!(command_line::screen(), "ask http://{}/", listener.local_addr()?)?;
    serve(&listener, Node::new(), PATIENCE)
}

#[cfg(test)]
mod tests;
