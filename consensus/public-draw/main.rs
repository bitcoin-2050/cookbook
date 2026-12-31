//! Draws the winners of a raffle from a block that nobody has seen yet, so that everybody can draw them again.
//!
//! `public-draw announce <list> <height> <winners>` before the block: the list has one name a line, and this gives two lines to publish with it.
//! `public-draw draw <mainnet|testnet4|signet|regtest> <headers> <height> <list> <fingerprint> <winners>` after it. The headers are
//! one a line, in hexadecimal, from the first block of the network, as `getblockheader <hash> false` gives them.

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::BlockHash;

#[path = "../shared/checked_chain.rs"]
mod checked_chain;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
use checked_chain::{CheckedChain, block_of_the_draw, now, parameters_of, read_headers};

mod raffle;
use raffle::{Announcement, Entrants, draw, fingerprint_in};

fn main() -> ExitCode {
    command_line::ended("public-draw", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["announce", list, height, winners] => {
            let announcement =
                Announcement::new(&read_list(list)?, number(height)?, number(winners)?)?;
            let fingerprint = announcement.fingerprint();
            Ok(writeln!(command_line::screen(), "{announcement}\nfingerprint {fingerprint}")?)
        }
        ["draw", network, headers, height, list, fingerprint, winners] => {
            let (entrants, announced) = (read_list(list)?, fingerprint_in(fingerprint)?);
            let (height, winners) = (number(height)?, number(winners)?);
            Announcement::new(&entrants, height, winners)?.check(&announced)?;
            let headers = read_headers(Path::new(headers))?;
            // The whole chain, with all its work: a few headers made for this draw are refused.
            let chain = CheckedChain::check_whole(headers, parameters_of(network)?, now()?)?;

            let block = block_of_the_draw(&chain, height)?;
            let names = draw(&block, &entrants, winners)?;
            Ok(write!(command_line::screen(), "{}", sentences(height, &block, &names))?)
        }
        _ => Err(
            "usage: public-draw announce <list> <height> <winners> | public-draw draw <network> <headers> \
                  <height> <list> <fingerprint> <winners>"
                .into(),
        ),
    }
}

fn read_list(file: &str) -> Result<Entrants, String> {
    let list = fs::read_to_string(file).map_err(|error| match error.kind() {
        io::ErrorKind::InvalidData => {
            format!("{file}: save it as UTF-8, so that all read the same names")
        }
        _ => format!("{file}: {error}"),
    })?;
    Entrants::read(&list).map_err(|error| format!("{file}: {error}"))
}

fn number(text: &str) -> Result<usize, String> {
    text.parse().map_err(|_| format!("`{text}` is not a number that fits here"))
}

fn sentences(height: usize, block: &BlockHash, names: &[&str]) -> String {
    let winners = (1..).zip(names).map(|(place, name)| format!("{place}: {name}\n"));
    format!("block {height}: {block}\n") + &winners.collect::<String>()
}

#[cfg(test)]
mod tests;
