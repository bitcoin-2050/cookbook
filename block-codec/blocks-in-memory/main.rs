//! Holds the blocks that are asked for again and again in memory, a third smaller, for an explorer or an indexer: more of them in the same room.
//!
//! `blocks-in-memory <blocks.hex> [<megabytes>]`: one block a line, in hexadecimal, as a node gives them with `getblock <hash> 0`.

use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/block_lists.rs"]
mod block_lists;
mod cache;
#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[path = "../../zstd/shared/recent.rs"]
mod recent;
#[path = "../shared/whole_block.rs"]
mod whole_block;

use block_lists::for_each_block;
use cache::BlockCache;
use command::{Outcome, run, say};
use whole_block::hash_of_whole;

const USAGE: &str = "usage: blocks-in-memory <blocks.hex> [<megabytes>]";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [list] => hold(Path::new(list), 500_000_000),
        [list, megabytes] => {
            let text = megabytes.to_string_lossy();
            let bytes = text.parse::<usize>().ok().and_then(|number| number.checked_mul(1_000_000));
            hold(
                Path::new(list),
                bytes.ok_or_else(|| format!("{text}: give a number of megabytes"))?,
            )
        }
        _ => Err(USAGE.into()),
    })
}

fn hold(list: &Path, room_bytes: usize) -> Outcome {
    let mut cache = BlockCache::with_room_for(room_bytes);
    let (mut given_bytes, mut hashes) = (0, Vec::new());
    for_each_block(list, |_, block| {
        let hash = hash_of_whole(block)?;
        given_bytes += block.len();
        cache.put(hash, block)?;
        hashes.push(hash);
        Ok(())
    })?;
    say(format!("{}, {given_bytes} bytes", counted::blocks(hashes.len())));
    let records = &cache.records;
    say(format!("held in memory: {}, in {} bytes", records.len(), records.value_bytes()));
    let read_bytes: usize = hashes.iter().filter_map(|hash| cache.get(hash)).map(|b| b.len()).sum();
    say(format!("{read_bytes} bytes read back"));
    Ok(())
}

#[cfg(test)]
mod tests;
