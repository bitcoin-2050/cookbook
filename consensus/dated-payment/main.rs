//! Tells when a payment that was signed ahead of time can leave: a rent of next month, a gift, an inheritance.
//!
//! `dated-payment <mainnet|testnet4|signet|regtest> <headers> <transaction> [<height>…]`: in hexadecimal, the headers one a line, from
//! the first block of the chain to the last. The heights are those of the blocks where the coins came, one for each input: they count
//! when an input waits for the age of its coin. The answer is `now` when it can leave, and the program ends with an error otherwise, or when
//! the date that is written in it does not count: a script would send it months too early.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::{Transaction, hex};

#[path = "../shared/checked_chain.rs"]
mod checked_chain;
#[path = "../shared/command_line.rs"]
mod command_line;
use checked_chain::{CheckedChain, now, parameters_of, read_headers};

#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod dates;
use counted::counted;
use dates::{Age, Clock, Departure, age_wanted_by, departure_at_age, departure_of};

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;
const TOO_EARLY: &str = "too early: the network would refuse it";
const DATE_IS_LOST: &str = "nothing holds this payment until its date: sign it again, or send it yourself if it may leave today";

fn main() -> ExitCode {
    command_line::ended("dated-payment", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [network, headers, file, coin_heights @ ..] = arguments.as_slice() else {
        let usage = "usage: dated-payment <network> <headers> <transaction> [<height of the block of each coin>…]";
        return Err(usage.into());
    };
    let transaction = read_transaction(file)?;
    let headers = read_headers(Path::new(headers))?;
    let chain = CheckedChain::check_whole(headers, parameters_of(network)?, now()?)?;
    let clock = Clock::of_chain(&chain)?;

    // It leaves once its day has come, and once each of its coins is old enough: the last of these counts.
    let date = departure_of(&transaction, clock);
    let coins = waits_of_the_coins(&transaction, coin_heights, &chain)?;
    writeln!(command_line::screen(), "{}", sentences_of(&date, &coins, clock).join("\n"))?;
    Ok(may_be_sent(&date, &coins)?)
}

/// A script sends the payment as soon as this is good. So a date that was lost is no reason to send: somebody has to read it first.
fn may_be_sent(date: &Departure, coins: &[(usize, Departure)]) -> Result<(), &'static str> {
    match date {
        Departure::NowWhateverItsDate => Err(DATE_IS_LOST),
        Departure::Now if coins.is_empty() => Ok(()),
        _ => Err(TOO_EARLY),
    }
}

/// Everything that it waits for, one a line, or that it can leave.
fn sentences_of(date: &Departure, coins: &[(usize, Departure)], clock: Clock) -> Vec<String> {
    let next_block = clock.next_height.value();
    let mut sentences = Vec::new();
    for (index, wait) in coins {
        let sentence = sentence_of(wait, next_block);
        sentences.push(format!("input {index} waits for the age of its coin: {sentence}"));
    }
    if coins.is_empty() {
        sentences.push(sentence_of(date, next_block));
    } else if !is_now(date) {
        sentences.push(format!("it waits for its date too: {}", sentence_of(date, next_block)));
    }
    sentences
}

fn is_now(departure: &Departure) -> bool {
    matches!(departure, Departure::Now | Departure::NowWhateverItsDate)
}

/// The inputs whose coin is not old enough, and how long each waits.
fn waits_of_the_coins(
    transaction: &Transaction,
    coin_heights: &[String],
    chain: &CheckedChain,
) -> Result<Vec<(usize, Departure)>, String> {
    let (given, inputs) = (coin_heights.len(), transaction.inputs.len());
    if given > 0 && given != inputs {
        // One too few or too many, and each height may be that of another coin.
        let heights = counted(given as u64, "height");
        let inputs = counted(inputs as u64, "input");
        return Err(format!(
            "{heights} for {inputs}: give the height of the block of each coin, in the order of the inputs"
        ));
    }
    let mut waits = Vec::new();
    for (index, input) in transaction.inputs.iter().enumerate() {
        let Some(age) = age_wanted_by(transaction, input) else {
            continue;
        };
        let height = coin_heights.get(index).ok_or_else(|| {
            let age = match &age {
                Age::Blocks(blocks) => counted(i64::from(*blocks), "block"),
                Age::Seconds(seconds) => counted(i64::from(seconds.div_ceil(3_600)), "hour"),
            };
            format!(
                "input {index} waits until its coin is {age} old: give the heights of the blocks where the coins came, one for each input"
            )
        })?;
        let height = height.parse().map_err(|_| format!("`{height}` is not a height"))?;
        let departure = departure_at_age(&age, height, chain)?;
        if departure != Departure::Now {
            waits.push((index, departure));
        }
    }
    Ok(waits)
}

fn sentence_of(departure: &Departure, next_block: u32) -> String {
    match departure {
        Departure::Now => format!("it can leave now, in block {next_block}"),
        Departure::NowWhateverItsDate => {
            "its date does not count: no input asks for it. It can leave now".to_owned()
        }
        Departure::InBlock { height, blocks_to_wait } => {
            let blocks = counted(i64::from(*blocks_to_wait), "block");
            format!("it can leave in block {height}: {blocks} to wait")
        }
        Departure::InSeconds(..HOUR) => "it can leave in less than an hour".to_owned(),
        Departure::InSeconds(seconds) => {
            let (days, hours) = (seconds / DAY, seconds % DAY / HOUR);
            format!("it can leave in {} and {}", counted(days, "day"), counted(hours, "hour"))
        }
    }
}

fn read_transaction(file: &str) -> Result<Transaction, String> {
    let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    let bytes = hex::decode(text.trim()).ok();
    let transaction = bytes.and_then(|bytes| Transaction::decode_exact(&bytes).ok());
    transaction.ok_or_else(|| format!("{file}: not one transaction in hexadecimal"))
}

#[cfg(test)]
mod tests;
