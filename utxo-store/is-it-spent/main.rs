//! Tells whether a coin is still there, and what it holds. The recipe is in `lookup.rs`.
//!
//! `is-it-spent <folder of coins> <transaction identifier> <output number>`, with the folder that `follow-chain` keeps.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod lookup;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;

use bitcoin2050_primitives::OutPoint;
use lookup::Coins;

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let [folder, txid, output] = words.as_slice() else {
        return Err("usage: is-it-spent <folder of coins> <transaction> <output number>".into());
    };
    let coin = coin_named(txid, output)?;
    let coins = Coins::open(Path::new(folder)).map_err(|error| format!("{folder}: {error}"))?;
    command::say(describe(&coins, coin)?)
}

fn coin_named(txid: &str, output: &str) -> Result<OutPoint, String> {
    // `parse` reads the identifier as explorers show it, the reverse of what blocks hold.
    let txid = txid.trim().parse().map_err(|error| format!("{txid}: {error}"))?;
    let output_index =
        output.parse().map_err(|_| format!("{output}: give the number of an output, from 0"))?;
    Ok(OutPoint { txid, output_index })
}

fn describe(coins: &Coins, coin: OutPoint) -> Result<String, Box<dyn Error>> {
    let height = coins.height();
    Ok(match coins.look(coin)? {
        Some((amount, made_by)) => {
            format!("unspent at block {height}: {amount}, made by block {made_by}")
        }
        None => format!("not there at block {height}: spent, or never made"),
    })
}

#[cfg(test)]
mod tests;
