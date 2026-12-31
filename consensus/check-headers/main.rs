//! Checks chains of headers from the first block, and tells which one has the most work.
//!
//! `check-headers <mainnet|testnet4|signet|regtest> <file>...`: each file holds one header a line, in hexadecimal,
//! as a node gives them with `getblockheader <hash> false`.

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_consensus::{ChainParameters, UnixTimeSeconds};

#[path = "../shared/command_line.rs"]
mod command_line;

#[path = "../shared/checked_chain.rs"]
mod checked_chain;
use checked_chain::{CheckedChain, now, parameters_of, read_headers};

fn main() -> ExitCode {
    command_line::ended("check-headers", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let (network, files) = match arguments.as_slice() {
        [network, files @ ..] if !files.is_empty() => (network, files),
        _ => return Err("usage: check-headers <network> <file>…".into()),
    };
    follow_the_most_work(files, parameters_of(network)?, now()?, &mut command_line::screen())
}

fn follow_the_most_work(
    files: &[String],
    network: &ChainParameters,
    now: UnixTimeSeconds,
    output: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let mut best: Option<(&String, CheckedChain)> = None;
    for file in files {
        let headers = read_headers(Path::new(file));
        // One bad source must not hide the others.
        let chain = match headers.and_then(|headers| CheckedChain::check(headers, network, now)) {
            Ok(chain) => chain,
            Err(error) => {
                writeln!(output, "{file}: refused: {error}")?;
                continue;
            }
        };
        let (height, work) = (chain.height(), chain.work.hashes());
        let state = if chain.is_whole { "" } else { ", too few: not the whole chain" };
        writeln!(output, "{file}: height {height}, {work} hashes of work{state}")?;
        // The most work wins, not the longest. At equal work, the first seen stays.
        if chain.is_whole && best.as_ref().is_none_or(|(_, best)| chain.work > best.work) {
            best = Some((file, chain));
        }
    }
    let (file, chain) = best.ok_or("no file has a chain to follow")?;
    let tip_hash = chain.hash_at(chain.height()).ok_or("no header")?;
    Ok(writeln!(output, "follow {file}: its last block is {tip_hash}")?)
}

#[cfg(test)]
mod tests;
