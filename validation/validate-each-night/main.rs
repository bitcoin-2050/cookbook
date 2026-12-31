//! Validates each night the blocks that a node received since the night before, and keeps the coins on the disk. It also reads a thirtieth of
//! the old blocks again, since a disk loses a bit now and then.
//!
//! `validate-each-night <folder blocks of the node> <mainnet|testnet4|signet|regtest> <folder of its own>`. The node may be running. The
//! first night validates the whole chain. Stopped at any moment, it goes on from there the next time.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/branches.rs"]
mod branches;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/ledger.rs"]
mod ledger;
mod month;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/old_blocks.rs"]
mod old_blocks;
use ledger::Ledger;
use month::{Part, read_a_part_again, trouble_of};
use networks::network_called;

/// The last blocks can still be replaced by those of another branch: they wait for the next night.
const BLOCKS_LEFT_FOR_TOMORROW: usize = 6;

fn main() -> ExitCode {
    command::run(|words| {
        let [blocks, network, folder] = words else {
            return Err("usage: validate-each-night <folder blocks of the node> <network> \
                        <folder of its own>"
                .into());
        };
        let mut ledger =
            Ledger::open(Path::new(blocks), network_called(network)?, Path::new(folder))?;
        let step = ledger.catch_up(BLOCKS_LEFT_FOR_TOMORROW, &mut |height| {
            writeln!(io::stderr(), "valid up to block {height}") // the first night is long
        })?;
        let ones = if step.new_blocks == 1 { "one" } else { "ones" };
        writeln!(
            command::screen(),
            "valid up to block {}, {} new {ones}",
            step.height,
            step.new_blocks
        )?;
        if let Some(trouble) = trouble_of(&step) {
            return Err(trouble.into());
        }
        if step.new_blocks == step.height {
            return Ok(ExitCode::SUCCESS); // the first night has just read them all
        }
        let old_count = step.height + 1 - step.new_blocks;
        let Part { blocks, damage } = read_a_part_again(&ledger, Path::new(folder), old_count)?;
        if let Some(damage) = damage {
            return Err(damage.into());
        }
        writeln!(
            command::screen(),
            "old blocks read again: {} to {}",
            blocks.start,
            blocks.end - 1
        )?;
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
mod tests;
