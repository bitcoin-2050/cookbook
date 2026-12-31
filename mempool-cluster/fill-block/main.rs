//! Chooses which waiting transactions go into a block, and in which order, to earn the most.
//!
//! `fill-block <mempool.json> [weight units]`: the file is what a node answers to `getrawmempool true`

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/mempool.rs"]
mod mempool;
#[path = "../shared/order.rs"]
mod order;

use mempool::{USUAL_ROOM_WEIGHT_UNITS, Waiting, next_block};

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let (path, room) = match arguments {
        [path] => (path, USUAL_ROOM_WEIGHT_UNITS),
        [path, room] => {
            let room = room.to_str().and_then(|room| room.parse::<u32>().ok());
            let room = room.ok_or("the room of the block: a number of weight units is expected")?;
            (path, i64::from(room))
        }
        _ => return Err("usage: fill-block <mempool.json> [weight units]".into()),
    };
    let waiting = Waiting::read(Path::new(path))?;
    if waiting.transactions.is_empty() {
        return Ok("no transaction waits in this file: the block is empty".to_owned());
    }
    let block = next_block(&waiting.transactions, room)?;

    let mut lines: Vec<&str> = block.iter().map(|&place| waiting.txids[place].as_str()).collect();
    let chosen = || block.iter().map(|&place| &waiting.transactions[place]);
    let fee_sats: i64 = chosen().map(|transaction| transaction.brings).sum();
    let weight_units: i64 = chosen().map(|transaction| transaction.takes).sum();
    let sum = format!("{fee_sats} satoshis for {weight_units} weight units");
    lines.push(&sum);
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests;
