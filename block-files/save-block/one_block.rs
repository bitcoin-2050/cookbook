//! Takes one block out of the files of a node.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_block_files::{BlockHash, IndexedBlock, NodeChain};
use bitcoin2050_primitives::BlockIntegrity;

use crate::held_file;

/// What a hash takes in hexadecimal. What is shorter is a height.
const HASH_CHARACTERS: usize = 64;

/// The height of a block and its bytes, as nodes send them to each other. `wanted` is its hash or its height.
pub fn take_out(chain: &NodeChain, wanted: &str) -> Result<(u32, Vec<u8>), Box<dyn Error>> {
    // This looks in memory: only the block that you want is read.
    let (height, block) = find(chain, wanted)?;
    let mut reader = chain.reader();
    let stored = reader.read_block(block)?;
    // A disk may change a bit without a word: the block is compared with what its header says of it.
    let integrity = stored.decode()?.integrity();
    if matches!(integrity, BlockIntegrity::OtherTransactions | BlockIntegrity::OtherWitnesses) {
        return Err(format!("block {height} is damaged in the files of the node").into());
    }
    Ok((height, stored.bytes.to_vec()))
}

fn find<'chain>(
    chain: &'chain NodeChain,
    wanted: &str,
) -> Result<(u32, &'chain IndexedBlock), Box<dyn Error>> {
    if wanted.len() == HASH_CHARACTERS {
        let block_hash: BlockHash = wanted.parse()?;
        return Ok(chain.find(&block_hash).ok_or("this block is not on the chain")?);
    }
    let height = wanted.parse().map_err(|_| format!("`{wanted}` is no hash and no height"))?;
    let last = chain.blocks().next_back().map_or(0, |(height, _)| height);
    let block = chain.block_at(height);
    Ok((height, block.ok_or_else(|| format!("the chain ends at block {last}"))?))
}

/// Writes a file that is there whole, or not at all. It never replaces one.
pub fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.try_exists()? {
        return Err(io::Error::other("it is there already, and is not replaced"));
    }
    let unfinished = with_ending(path, &format!(".{}.unfinished", std::process::id()));
    // What a program of the same number left when it was cut, or a link that somebody put there: it goes away, and is never followed.
    fs::remove_file(&unfinished).ok();
    let mut file = File::create_new(&unfinished)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    written.and_then(|()| rename_to_free(&unfinished, path)).inspect_err(|_| {
        let _ = fs::remove_file(&unfinished); // the first error is the one to say
    })
}

/// `rename` alone would write over a file that came while we were writing ours.
pub fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        Err(_) => rename_alone(from, to),
    }
}

/// For a disk that knows no second name for a file, as most USB sticks. An empty file holds the name for us until ours takes its place: `rename` alone would
/// say to two programs at once that it is done, and keep the last one.
pub fn rename_alone(from: &Path, to: &Path) -> io::Result<()> {
    File::create_new(to)?;
    held_file::rename(from, to).inspect_err(|_| {
        fs::remove_file(to).ok(); // the empty one
    })
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(ending);
    PathBuf::from(name)
}
