//! The gift cards of a shop, sold and paid with from the command line. The recipe is in `cards.rs`.
//!
//! `gift-cards <folder> sell <cents> [code printed on the card]`, `pay <code>... <cents>`, `balance <code>`, `owed`, and
//! `go-back` after a damage.

use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

mod cards;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/things.rs"]
mod things;
use counted::counted;

use cards::{Cards, KEPT, MOST_CENTS, Receipt, is_amount, new_code};
use things::{NotOpened, Things};

const USAGE: &str = "usage: gift-cards <folder> sell <cents> [code] | pay <code>... <cents> | balance <code> | owed | go-back";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (folder, order) = words.split_first().ok_or(USAGE)?;
    let in_words = |error| what_to_do(folder, &error);
    let folder = Path::new(folder);
    match order {
        ["sell", cents, code @ ..] if code.len() <= 1 => {
            let cents = cents_of(cents)?;
            let code = code.first().map_or_else(new_code, |code| Ok((*code).to_owned()))?;
            let receipt = Cards::open_or_make(folder).map_err(in_words)?.sell(&code, cents)?;
            let Receipt { number, cents_left } = receipt;
            let line = format!("{code} holds {cents_left} cents, receipt {number}");
            told_once(writeln!(io::stdout(), "{line}").map_err(Into::into), &line)
        }
        ["pay", code, cents] => {
            let cents = cents_of(cents)?;
            let receipt = Cards::open(folder).map_err(in_words)?.pay(code, cents)?;
            let Receipt { number, cents_left } = receipt;
            command::say(format!("paid, {} left, receipt {number}", counted(cents_left, "cent")))
        }
        ["pay", codes @ .., cents] if codes.len() > 1 => {
            let cents = cents_of(cents)?;
            let mut cards = Cards::open(folder).map_err(in_words)?;
            let Receipt { number, cents_left } = cards.pay_with_several(codes, cents)?;
            command::say(format!(
                "paid, {} left on these cards, receipt {number}",
                counted(cents_left, "cent")
            ))
        }
        ["balance", code] => {
            let cents = Cards::open(folder).map_err(in_words)?.balance(code)?;
            command::say(format!("{} left", counted(cents, "cent")))
        }
        ["owed"] => {
            let (count, cents) = Cards::open(folder).map_err(in_words)?.owed()?;
            command::say(format!("cards: {count}, owed: {}", counted(cents, "cent")))
        }
        ["go-back"] => {
            let last = Things::open_before_the_damage(folder, KEPT).map_err(in_words)?.last_step();
            command::say(format!("the last receipt is {last}: do again what those after it say"))
        }
        _ => Err(USAGE.into()),
    }
}

/// The code is nowhere else, and the customer has paid: when whoever read us is gone, or their disk is full, the line is said as an error, with the code.
fn told_once(said: Result<(), Box<dyn Error>>, line: &str) -> Result<(), Box<dyn Error>> {
    said.map_err(|error| {
        format!("the card is sold, and nobody read this line ({error}): {line}").into()
    })
}

fn receipts(first: u64, last: u64) -> String {
    if first == last { format!("receipt {first}") } else { format!("receipts {first} to {last}") }
}

/// The same in the words of a shop.
fn what_to_do(folder: &str, error: &NotOpened) -> String {
    match error {
        NotOpened::NothingHere => format!("{folder}: no card was ever sold in this folder"),
        NotOpened::Damaged { last_step, lost_steps } => format!(
            "{folder}: a file is damaged or missing, and {} cannot be read. Nothing was changed. Put back your last \
             copy of the folder, or run `gift-cards {folder} go-back`: then do again the sales and the payments of the receipts that \
             are missing, before you take a card",
            receipts(last_step + 1, last_step + lost_steps),
        ),
        NotOpened::NoWayBack(reason) => format!(
            "{folder}: a file is damaged or missing, and no receipt can be read. Nothing was changed. Put back your last copy of the \
             folder: then do again the sales and the payments of the receipts that came after it, before you take a card ({reason})"
        ),
        other => format!("{folder}: {other}"),
    }
}

fn cents_of(text: &str) -> Result<u64, String> {
    match text.parse() {
        Ok(cents) if is_amount(cents) => Ok(cents),
        _ => Err(format!("{text}: give a number of cents, from 1 to {MOST_CENTS}")),
    }
}

#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[cfg(test)]
mod tests;
