//! Takes one block out of the files of a node, by its hash or by its height, and writes it in a file.
//!
//! `save-block <folder blocks of the node> <network> <hash or height> <new file>`

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_block_files::NodeChain;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/network.rs"]
mod network;

mod one_block;
use one_block::{take_out, write_new};

fn main() -> ExitCode {
    command_line::ended("save-block", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [folder, network, wanted, file] = arguments.as_slice() else {
        return Err(
            "usage: save-block <folder `blocks`> <network> <hash or height> <new file>".into()
        );
    };
    let magic = network::magic_of(network)?;
    let chain = NodeChain::open(Path::new(folder), magic)?;
    let (height, bytes) = take_out(&chain, wanted)?;
    write_new(Path::new(file), &bytes).map_err(|error| format!("{file}: {error}"))?;
    writeln!(command_line::screen(), "block {height}, {} bytes, in {file}", bytes.len())?;
    Ok(())
}

#[cfg(test)]
mod tests;
