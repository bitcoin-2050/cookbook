//! What a branch and the ledger say to each other, over a private call.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::ledger::{Ledger, Refusal, Transfer};

/// Both ends say it: another program with the same keys is not this one.
pub const PURPOSE: &str = "ledger of my-bank v1";
/// Somebody who holds the line may let a request go an hour later. The branch has asked again since, or gone home.
const OLDEST_REQUEST: Duration = Duration::from_secs(30);

/// Answers everything that a branch asks in a call. Its name comes from its key, and never from what it says.
pub fn answer_a_branch(
    ledger: &Arc<Mutex<Ledger>>,
    branch: &mut KnownPeer,
) -> Result<u64, CallError> {
    let name = branch.person().name.clone();
    let mut done = 0;
    loop {
        let (word, bytes) = match branch.hear_any() {
            Err(CallError::HungUp) => return Ok(done),
            heard => heard?,
        };
        if branch.said_ago() > OLDEST_REQUEST {
            branch.decline("this was said too long ago: ask again")?;
            continue;
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let answer = {
            let mut ledger = ledger.lock().unwrap_or_else(PoisonError::into_inner);
            match word.as_str() {
                "transfer" => {
                    Transfer::read(&text).and_then(|asked| ledger.transfer(&name, &asked))
                }
                "balance" => ledger.balance(&name, &text),
                _ => Err(Refusal::NotATransfer),
            }
        };
        match answer {
            Ok(cents) => branch.say("left", cents.to_string().as_bytes())?,
            Err(why) => branch.decline(&why.to_string())?,
        }
        done += 1;
    }
}

/// Asks for a transfer, and gives what is left to the payer. When the line is cut before the answer, nobody at the branch knows whether it
/// was done: call again, and ask the same thing with the same number.
pub fn ask(ledger: &mut KnownPeer, transfer: &Transfer) -> Result<u64, CallError> {
    ledger.say("transfer", transfer.text().as_bytes())?;
    cents_in(&ledger.hear("left")?)
}

pub fn ask_balance(ledger: &mut KnownPeer, account: &str) -> Result<u64, CallError> {
    ledger.say("balance", account.as_bytes())?;
    cents_in(&ledger.hear("left")?)
}

fn cents_in(bytes: &[u8]) -> Result<u64, CallError> {
    let cents = str::from_utf8(bytes).ok().and_then(|text| text.parse().ok());
    cents.ok_or_else(|| CallError::Declined("the ledger answered something else".to_owned()))
}
