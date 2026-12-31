//! Finds what blocks pay to an address, and adds it up.
//!
//! `payments-to <address> <file>`: the file holds one block a line, in hexadecimal, as a node gives them with
//! `getblock <hash> 0`.

use std::collections::HashSet;
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::process::ExitCode;

use bitcoin2050_primitives::SerializedAmount;
use bitcoin2050_primitives::address::AddressPrefixes;

#[path = "../shared/command.rs"]
mod command;
mod payments;
use payments::{payments_to, read_block, script_of};

fn main() -> ExitCode {
    command::run(|words| {
        let [address, file] = words else {
            return Err("usage: payments-to <address> <file of blocks>".into());
        };
        let script = script_of(address).map_err(|error| format!("{address}: {error}"))?;
        let blocks = File::open(file).map_err(|error| format!("{file}: {error}"))?;
        let output = &mut command::screen();
        let searched = print_payments(&script, BufReader::new(blocks), output)?;
        let said = conclusion(address, &searched).map_err(|error| format!("{file}: {error}"))?;
        writeln!(output, "{said}")?;
        Ok(ExitCode::SUCCESS)
    })
}

/// What was read, and what it paid in all.
struct Searched {
    blocks: usize,
    total: SerializedAmount,
}

/// "Nothing was paid" is an answer only when something was read, and in the blocks of the right network.
fn conclusion(address: &str, searched: &Searched) -> Result<String, &'static str> {
    let Searched { blocks, total } = *searched;
    if blocks == 0 {
        return Err("there is no block in this file, so there is no answer");
    }
    if total != SerializedAmount(0) {
        return Ok(format!("{total} in all, blocks read: {blocks}"));
    }
    let network = match AddressPrefixes::of_address(address) {
        Some(AddressPrefixes::MAINNET) => "the main network",
        _ => "a test network",
    };
    Ok(format!("nothing was paid to this address of {network}, blocks read: {blocks}"))
}

/// One block at a time: the file may hold the whole chain.
fn print_payments(
    script: &[u8],
    blocks: impl BufRead,
    output: &mut impl Write,
) -> Result<Searched, Box<dyn Error>> {
    let mut known_blocks = HashSet::new();
    let mut total_sats: i64 = 0;
    for (number, line) in (1..).zip(blocks.lines()) {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let block = read_block(&line).map_err(|error| format!("line {number}: {error}"))?;
        if !known_blocks.insert(block.block_hash()) {
            continue; // written twice in the file, it pays once
        }
        for payment in payments_to(script, &block) {
            writeln!(output, "{} pays {}", payment.txid, payment.amount)?;
            let sum = total_sats.checked_add(payment.amount.0); // in satoshis
            total_sats = sum.ok_or("more bitcoins than there will ever be")?;
        }
    }
    Ok(Searched { blocks: known_blocks.len(), total: SerializedAmount(total_sats) })
}

#[cfg(test)]
mod tests;
