//! Lists the blocks of a node in the order of the chain, from its files: height, hash, size, transactions.
//!
//! `list-chain <folder blocks of the node> <network>`. The node may be running.

use std::error::Error;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_block_files::NodeChain;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/network.rs"]
mod network;
#[path = "../shared/whole_block.rs"]
mod whole_block;

mod every_block;
use every_block::list;

fn main() -> ExitCode {
    command_line::ended("list-chain", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [folder, network] = arguments.as_slice() else {
        return Err("usage: list-chain <folder `blocks`> <network>".into());
    };
    let magic = network::magic_of(network)?;
    let chain = NodeChain::open(Path::new(folder), magic)?;
    let mut output = BufWriter::new(io::stdout().lock());
    list(&chain, &mut output)?;
    Ok(output.flush()?)
}

#[cfg(test)]
mod tests;
