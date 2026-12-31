//! Checks a chain with the coins that somebody lends. Whoever lends them may lie, and is caught.
//!
//! `check-with-lent-coins keys <name>`, once on each side. On the machine that has everything, `check-with-lent-coins lend <folder blocks>
//! <network> <secret key> <folder of those who may borrow> <address> [--from-anywhere]`. On the one that has the blocks and the hints alone,
//! `check-with-lent-coins check <folder blocks> <network> <hints> <secret key> <public key of the lender> <address>`.
//! `check-with-lent-coins attacks <folder blocks> <network> <hints>` shows what a liar and a stranger get.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_private_line::{
    Caller, Door, KnownPeer, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

mod attacks;
mod checking;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod lending;
#[path = "../shared/listen.rs"]
mod listen;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/rest.rs"]
mod rest;
use checking::{Checked, check};
use counted::{counted, one_or_many};
use lending::{PURPOSE, borrow, lend};
use listen::listen;
use networks::network_called;
use rest::refuse_a_rest;

const USAGE: &str = "usage: check-with-lent-coins keys <name> \
    | lend <blocks> <network> <secret key> <folder of the borrowers> <address> [--from-anywhere] \
    | check <blocks> <network> <hints> <secret key> <public key of the lender> <address> \
    | attacks <blocks> <network> <hints>";

fn main() -> ExitCode {
    command::run(|words| {
        let said = match words {
            ["keys", name] => {
                let digits = fingerprint(&new_key_files(name)?.key);
                format!("{name}.secret stays here\n{name}.public is for the other side: {digits}")
            }
            ["lend", blocks, network, secret, borrowers, address, option @ ..]
                if option.len() < 2 =>
            {
                let (chain, _) = open(blocks, network)?;
                let people = PeopleInFolder::new(Path::new(borrowers))?;
                let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, people)?;
                let listener = listen(address, option.first().copied())?;
                let count = chain.blocks().count();
                let address = listener.local_addr()?;
                writeln!(
                    command::screen(),
                    "lending the coins of {} at {address}",
                    counted(count, "block")
                )?;
                serve(&listener, &Arc::new(door), move |address, borrower| {
                    let said = match borrower {
                        Ok(borrower) => lend_and_tell(borrower, &chain),
                        Err(refusal) => format!("{address}: {refusal}"),
                    };
                    let _ = writeln!(command::screen(), "{said}"); // a closed screen stops no lender
                })?;
                return Ok(ExitCode::SUCCESS);
            }
            ["check", blocks, network, hints, secret, lender, address] => {
                let (chain, parameters) = open(blocks, network)?;
                let hints = read(hints)?;
                let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
                let lender = read_person(Path::new(lender))?;
                let mut lender = caller.call(address, &lender)?;
                let checked =
                    check(&chain, parameters, &hints, |request| borrow(&mut lender, request))?;
                lender.hang_up()?;
                let Checked { blocks, unspent } = checked;
                writeln!(
                    command::screen(),
                    "{} right, {} unspent",
                    one_or_many(blocks, "block is", "blocks are"),
                    counted(unspent, "coin")
                )?;
                refuse_a_rest(&chain, blocks)?;
                return Ok(ExitCode::SUCCESS);
            }
            ["attacks", blocks, network, hints] => {
                let (chain, parameters) = open(blocks, network)?;
                attacks::play(chain, parameters, &read(hints)?)?.join("\n")
            }
            _ => return Err(USAGE.into()),
        };
        writeln!(command::screen(), "{said}")?;
        Ok(ExitCode::SUCCESS)
    })
}

fn open(
    blocks: &str,
    network: &str,
) -> Result<(NodeChain, &'static ChainParameters), Box<dyn Error>> {
    let (magic, parameters) = network_called(network)?;
    Ok((NodeChain::open(Path::new(blocks), magic)?, parameters))
}

fn read(file: &str) -> Result<Vec<u8>, String> {
    fs::read(file).map_err(|error| format!("{file}: {error}"))
}

fn lend_and_tell(mut borrower: KnownPeer, chain: &NodeChain) -> String {
    let name = borrower.person().name.clone();
    match lend(&mut borrower, chain) {
        Ok(block_count) => format!("{name}: the coins of {}", counted(block_count, "block")),
        Err(error) => format!("{name}: {error}"),
    }
}

#[cfg(test)]
mod tests;
