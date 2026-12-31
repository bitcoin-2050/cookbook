//! Prepares a block that pays a hundred miners at once, each for the work that it did.
//!
//! `pool-payouts <miners.csv> <owed.csv> <address of the pool>`: the first file has `address,work` on each line, the second one
//! `address,sats`, what the pool owes to those who had too little until now. It need not exist the first time. What will be owed once
//! this block is found goes in `<owed.csv>.next`. The block is the first one of a new regtest chain: in your pool, give your own chain and
//! your own waiting transactions in place of the two of this program.

use std::collections::HashSet;
use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Write};
use std::process::ExitCode;

use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::units::Sats;
use bitcoin2050_block_template::{ChunkSource, MiningChunk, MissingEntry, TemplateBuilder};
use bitcoin2050_consensus::UnixTimeSeconds;
use bitcoin2050_primitives::address::{Destination, encode_destination};
use bitcoin2050_script::SignatureVerifier;

#[path = "../shared/addresses.rs"]
mod addresses;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/memory_chain.rs"]
mod memory_chain;
use addresses::{NETWORK, script_of};
use memory_chain::MemoryChain;

mod payouts;
use payouts::{LEAST_PAID_SATS, Miner, Owed, shared_block};

const FIRST_LINE_OF_MINERS: &str = "address,work";
const FIRST_LINE_OF_OWED: &str = "address,sats";
/// Excel writes it at the start of a table that is saved as "CSV UTF-8".
const BYTE_ORDER_MARK: char = '\u{feff}';

fn main() -> ExitCode {
    command_line::ended("pool-payouts", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [miners_file, owed_file, pool_address] = arguments.as_slice() else {
        return Err("usage: pool-payouts <miners.csv> <owed.csv> <address of the pool>".into());
    };
    let table = fs::read_to_string(miners_file).map_err(|error| in_file(miners_file, error))?;
    let mut miners = read_miners(&table).map_err(|error| in_file(miners_file, error))?;
    let (owed, owed_miners) = read_owed(owed_file)?;
    add_those_who_left(&mut miners, owed_miners, &owed);
    let pool_script = script_of(pool_address)?;

    let (chain, transactions) = (MemoryChain::new(), NoTransaction);
    let (verifier, scripts) = (SignatureVerifier::new(), ScriptExecutionCache::new());
    let builder = TemplateBuilder::new(&chain, &verifier, &scripts);
    let now = UnixTimeSeconds::new(1_800_000_000); // in your pool, the clock
    let (template, shares) =
        shared_block(&builder, &transactions, &miners, &owed, &pool_script, now)?;

    let mut output = command_line::screen();
    for (miner, &sats) in miners.iter().zip(&shares.sats).filter(|(_, sats)| **sats > 0) {
        writeln!(output, "{} {}", miner.address, Sats::new(sats))?;
    }
    let next = format!("{owed_file}.next");
    write_owed(&next, &shares.owed).map_err(|error| in_file(&next, error))?;
    let (count, sats) = (shares.owed.len(), Sats::new(shares.owed.values().sum()));
    let miners_are = if count == 1 { "miner is" } else { "miners are" };
    writeln!(output, "{count} {miners_are} still owed {sats} in all, and {next} says who")?;
    let (pool, all) = (Sats::new(shares.pool_sats), template.coinbase_value);
    Ok(writeln!(output, "{pool} for the pool, of {all}")?)
}

fn in_file(file: &str, error: impl std::fmt::Display) -> String {
    format!("{file}: {error}")
}

fn read_miners(table: &str) -> Result<Vec<Miner>, String> {
    let lines = lines_of(table, FIRST_LINE_OF_MINERS)?.into_iter();
    Ok(lines.map(|(address, script, work)| Miner { address, script, work }).collect())
}

/// What is owed, and to whom: miners who did nothing today, as far as this file knows.
fn read_owed(file: &str) -> Result<(Owed, Vec<Miner>), String> {
    let table = match fs::read_to_string(file) {
        Ok(table) => table,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(error) => return Err(in_file(file, error)),
    };
    let lines = lines_of(&table, FIRST_LINE_OF_OWED).map_err(|error| in_file(file, error))?;
    let (mut owed, mut miners) = (Owed::new(), Vec::new());
    for (address, script, sats) in lines {
        owed.insert(address.clone(), sats);
        miners.push(Miner { address, script, work: 0 });
    }
    Ok((owed, miners))
}

/// Somebody who no longer works is paid too, when enough is owed to them. The others would take room in the block for nothing.
fn add_those_who_left(miners: &mut Vec<Miner>, owed_miners: Vec<Miner>, owed: &Owed) {
    let known: HashSet<Vec<u8>> = miners.iter().map(|miner| miner.script.clone()).collect();
    let is_to_be_paid = |miner: &Miner| {
        let is_enough = owed.get(&miner.address).is_some_and(|sats| *sats >= LEAST_PAID_SATS);
        is_enough && !known.contains(&miner.script)
    };
    miners.extend(owed_miners.into_iter().filter(is_to_be_paid));
}

/// The address, its script and the count of each line. The line of titles may be there or not: only these very words are titles, so that no
/// miner is ever taken for them. A spreadsheet may have put its mark at the start, and semicolons between the cells.
fn lines_of(table: &str, titles: &str) -> Result<Vec<(String, Vec<u8>, u64)>, String> {
    let (mut lines, mut scripts) = (Vec::new(), HashSet::new());
    let table = table.strip_prefix(BYTE_ORDER_MARK).unwrap_or(table).replace(';', ",");
    for (number, line) in (1..).zip(table.lines()) {
        let line = line.trim();
        if line.is_empty() || (number == 1 && line == titles) {
            continue;
        }
        let in_line = |words: String| format!("line {number}: {words}");
        let (address, count) =
            line.split_once(',').ok_or_else(|| in_line(format!("`{titles}` is expected")))?;
        let whole = |_| in_line(format!("`{count}` is not a whole number"));
        let count = count.trim().parse().map_err(whole)?;
        let script = script_of(address).map_err(in_line)?;
        if !scripts.insert(script.clone()) {
            return Err(in_line(format!("`{address}` is there twice")));
        }
        lines.push((usual_spelling(address, &script), script, count));
    }
    Ok(lines)
}

/// The same address may be written in capitals, as in a QR code. It has one spelling here, or what is owed to it would not be found again.
fn usual_spelling(address: &str, script: &[u8]) -> String {
    let destination = Destination::of_script(script);
    destination
        .map_or_else(|| address.to_owned(), |destination| encode_destination(&destination, NETWORK))
}

/// The file has its name once it is whole. Two programs that write it at once do not mix.
fn write_owed(file: &str, owed: &Owed) -> io::Result<()> {
    let unfinished = format!("{file}.{}.unfinished", std::process::id());
    let lines = owed.iter().map(|(address, sats)| format!("{address},{sats}\n"));
    let table = format!("{FIRST_LINE_OF_OWED}\n") + &lines.collect::<String>();
    // What a program of the same number left when it was cut, or a link that somebody put there: it goes away, and is never followed.
    fs::remove_file(&unfinished).ok();
    let mut new_file = File::create_new(&unfinished)?;
    new_file.write_all(table.as_bytes())?;
    new_file.sync_all()?;
    held_file::rename(unfinished, file)
}

/// The transactions that wait: none in this program.
struct NoTransaction;

impl ChunkSource for NoTransaction {
    fn chunks_in_mining_order(&self) -> impl Iterator<Item = Result<MiningChunk, MissingEntry>> {
        std::iter::empty()
    }
}

#[cfg(test)]
mod tests;
