//! Says what the new version of a transaction that waits has to pay, for nodes to take it in place of the old one.
//!
//! `replace-a-transaction <mempool.json> <txid> [virtual bytes]`: the file is what a node answers to `getrawmempool true`. The new
//! version spends the same coins as the old one, and has the same size unless you give another.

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
mod replacement;

use mempool::Waiting;
use replacement::replacement_of;

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let (path, txid, virtual_bytes) = match arguments {
        [path, txid] => (path, txid, None),
        [path, txid, size] => {
            let size = size.to_str().and_then(|size| size.parse().ok());
            let size = size.ok_or("the size: a number of virtual bytes is expected")?;
            (path, txid, Some(size))
        }
        _ => {
            let usage = "usage: replace-a-transaction <mempool.json> <txid> [virtual bytes]";
            return Err(usage.into());
        }
    };
    let waiting = Waiting::read(Path::new(path))?;
    let old = waiting.place_of(&txid.to_string_lossy())?;

    let new = replacement_of(&waiting.transactions, old, virtual_bytes)?;
    Ok(format!(
        "the old version and what spends it: {}, {} satoshis\nthe new version has to pay {} satoshis",
        new.replaced, new.replaced_sats, new.fee_sats
    ))
}

#[cfg(test)]
mod tests;
