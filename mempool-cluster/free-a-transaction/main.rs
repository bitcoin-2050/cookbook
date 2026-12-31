//! Says what to pay to get a transaction that is stuck into the next block, with a child that pays for both.
//!
//! `free-a-transaction <mempool.json> <txid> [weight units]`: the file is what a node answers to `getrawmempool true`
//!
//! The child spends an output of the transaction that is stuck: one that comes to you, whether you paid or were paid.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

mod child;
#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/mempool.rs"]
mod mempool;
#[path = "../shared/order.rs"]
mod order;

use child::{Answer, MOST_TOGETHER, MOST_VIRTUAL_BYTES_TOGETHER, fee_of_the_child};
use mempool::{USUAL_ROOM_WEIGHT_UNITS, Waiting};

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let (path, txid, room) = match arguments {
        [path, txid] => (path, txid, USUAL_ROOM_WEIGHT_UNITS),
        [path, txid, room] => {
            let room = room.to_str().and_then(|room| room.parse().ok());
            let room = room.ok_or("the room: a number of weight units is expected")?;
            (path, txid, room)
        }
        _ => {
            return Err("usage: free-a-transaction <mempool.json> <txid> [weight units]".into());
        }
    };
    let waiting = Waiting::read(Path::new(path))?;
    let stuck = waiting.place_of(&txid.to_string_lossy())?;
    Ok(match fee_of_the_child(&waiting.transactions, stuck, room)? {
        Answer::NoChildNeeded => "it is in the next block already".to_owned(),
        Answer::Pay(fee_sats) => format!("a child that pays {fee_sats} satoshis brings it in"),
        Answer::NoReasonableFee => {
            return Err("no reasonable fee is enough: the block has no room for the two".into());
        }
        Answer::GroupIsFull { count, virtual_bytes } => {
            return Err(format!(
                "no child can help: {count} transactions hang together with it, itself included, in {virtual_bytes} \
                 virtual bytes. Nodes refuse more than {MOST_TOGETHER}, or more than {MOST_VIRTUAL_BYTES_TOGETHER} \
                 virtual bytes. Wait until some are mined"
            )
            .into());
        }
    })
}

#[cfg(test)]
mod tests;
