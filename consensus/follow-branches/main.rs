//! Receives headers from several sources, keeps every branch, and says which one to follow and which blocks to undo.
//!
//! `follow-branches <mainnet|testnet4|signet|regtest> <file>...`: each file is what one source sent, one header a line, in
//! hexadecimal, from the first block of the network or from the block after one already known.

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/checked_chain.rs"]
mod checked_chain;
#[path = "../shared/command_line.rs"]
mod command_line;
use checked_chain::{now, parameters_of, read_headers};

mod branches;
use branches::{HeaderStore, receive_all};

fn main() -> ExitCode {
    command_line::ended("follow-branches", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let (network, files) = match arguments.as_slice() {
        [network, files @ ..] if !files.is_empty() => (network, files),
        _ => return Err("usage: follow-branches <network> <file>…".into()),
    };
    let mut store = HeaderStore::new(parameters_of(network)?);
    let (now, mut output) = (now()?, command_line::screen());
    for file in files {
        let mut news = Vec::new();
        match read_headers(Path::new(file)) {
            Ok(headers) => receive_all(&mut store, &headers, now, &mut |text| news.push(text))?,
            Err(error) => news.push(error), // the other sources still count
        }
        for text in news {
            writeln!(output, "{file}: {text}")?;
        }
    }
    let (height, hash) = store.tip().ok_or("no source sent the whole chain of this network")?;
    Ok(writeln!(output, "follow the chain that ends at block {height}, {hash}")?)
}

#[cfg(test)]
mod tests;
