//! Whether each input of a transaction may spend its coin, and why not.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::{self, Display};

use bitcoin2050_primitives::Transaction;
use bitcoin2050_script::{
    InputError, ScriptFlags, SignatureVerifier, SpentOutput, TransactionDigests, VerificationFlags,
    verify_input, verify_input_with_flags,
};

use crate::relay::{refusal_of_every_block, refusal_of_input, refusals};

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Valid,
    /// Valid in a block, but nodes do not pass it on. The reason ends with the name that they give.
    NotRelayed(String),
    Refused(String),
}

/// One verdict for each input. `coins` are those that the inputs spend, in order. In a server, make one `SignatureVerifier` when it
/// starts, and share it between threads.
pub fn judge(
    verifier: &SignatureVerifier,
    transaction: &Transaction,
    coins: &[SpentOutput],
) -> Result<Vec<Verdict>, Box<dyn Error>> {
    let digests = TransactionDigests::new(transaction, coins)?;
    let mut verdicts = Vec::new();
    for (input, (spends, coin)) in transaction.inputs.iter().zip(coins).enumerate() {
        // The rules of a block of today: no node accepts an input that breaks them.
        let in_a_block = verify_input(verifier, &digests, input, ScriptFlags::POST_TAPROOT);
        // What nodes ask besides, before they pass a transaction on.
        let relayed =
            verify_input_with_flags(verifier, &digests, input, VerificationFlags::STANDARD);
        verdicts.push(match (in_a_block, relayed) {
            (Ok(()), Ok(())) => match refusal_of_input(spends, coin) {
                None => Verdict::Valid,
                Some(why) => Verdict::NotRelayed(why.to_owned()),
            },
            (Ok(()), Err(why)) => Verdict::NotRelayed(in_words(&why)),
            // A node answers with the first rule of its own that is broken: its name is the one that you look for here.
            (Err(_), Err(why)) | (Err(why), Ok(())) => Verdict::Refused(in_words(&why)),
        });
    }
    Ok(verdicts)
}

/// What is wrong with the transaction itself, when each of its inputs may be good.
pub fn judge_the_whole(transaction: &Transaction, coins: &[SpentOutput]) -> Vec<Verdict> {
    if let Some(why) = refusal_of_every_block(transaction, coins) {
        return vec![Verdict::Refused(why.to_owned())];
    }
    refusals(transaction, coins).into_iter().map(Verdict::NotRelayed).collect()
}

impl Display for Verdict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Valid => formatter.write_str("valid"),
            Self::NotRelayed(why) => write!(formatter, "valid, not relayed: {why}"),
            Self::Refused(why) => write!(formatter, "refused: {why}"),
        }
    }
}

/// The sentence for people, and the name that every node gives.
fn in_words(why: &InputError) -> String {
    match why {
        InputError::Script(error) => format!("{} ({})", error.explanation(), error.name()),
        InputError::InputIndexOutOfRange { .. } | InputError::SpentOutputCount { .. } => {
            why.to_string()
        }
    }
}
