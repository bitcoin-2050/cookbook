//! Mines a chain in memory, without a node: each block on the one before, with transactions that spend the coins of the
//! blocks before.
//!
//! `chain-simulator <blocks with transactions> <new file>`: the file holds a block a line, in hexadecimal. A node started with
//! `-regtest`, on an empty folder, takes them one after the other with `submitblock`.

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_primitives::{Block, TransactionEncoding, hex};

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/memory_chain.rs"]
mod memory_chain;
#[path = "../shared/waiting.rs"]
mod waiting;

#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod simulator;
use counted::counted;
use simulator::simulate;

/// Two years of blocks: they are all in memory.
const MOST_BUSY_BLOCKS: u32 = 100_000;

fn main() -> ExitCode {
    command_line::ended("chain-simulator", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [busy_blocks, path] = arguments.as_slice() else {
        return Err("usage: chain-simulator <blocks with transactions> <new file>".into());
    };
    let busy_blocks = match busy_blocks.parse() {
        Ok(count) if count <= MOST_BUSY_BLOCKS => count,
        _ => {
            let words = format!("`{busy_blocks}`: a number of blocks, {MOST_BUSY_BLOCKS} at most");
            return Err(words.into());
        }
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();

    let blocks = simulate(busy_blocks, now.try_into()?)?;
    write_new(Path::new(path), &blocks).map_err(|error| format!("{path}: {error}"))?;
    let transactions: usize = blocks.iter().map(|block| block.transactions.len()).sum();
    Ok(writeln!(
        command_line::screen(),
        "{}, {}",
        counted(blocks.len(), "block"),
        counted(transactions, "transaction")
    )?)
}

/// The file has its name once all the blocks are in it, and never replaces another one.
fn write_new(path: &Path, blocks: &[Block]) -> io::Result<()> {
    if path.try_exists()? {
        return Err(io::Error::other("it is there already, and is not replaced"));
    }
    let mut unfinished = path.as_os_str().to_owned();
    unfinished.push(format!(".{}.unfinished", std::process::id()));
    let unfinished = Path::new(&unfinished);
    // What a program of the same number left when it was cut, or a link that somebody put there: it goes away, and is never followed.
    fs::remove_file(unfinished).ok();
    let mut file = BufWriter::new(File::create_new(unfinished)?);
    let written = blocks.iter().try_for_each(|block| {
        writeln!(file, "{}", hex::encode(&block.encode(TransactionEncoding::WithWitness)))
    });
    let written = written.and_then(|()| file.flush()).and_then(|()| file.get_ref().sync_all());
    written.and_then(|()| rename_to_free(unfinished, path)).inspect_err(|_| {
        let _ = fs::remove_file(unfinished); // the first error is the one to say
    })
}

/// `rename` alone would write over a file that came while we were writing ours.
fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        Err(_) => rename_alone(from, to),
    }
}

/// For a disk that knows no second name for a file, as most USB sticks. An empty file holds the name for us until ours takes its place: `rename` alone would
/// say to two programs at once that it is done, and keep the last one.
fn rename_alone(from: &Path, to: &Path) -> io::Result<()> {
    File::create_new(to)?;
    held_file::rename(from, to).inspect_err(|_| {
        fs::remove_file(to).ok(); // the empty one
    })
}

#[cfg(test)]
mod tests;
