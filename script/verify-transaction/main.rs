//! Says whether each input of a transaction may spend its coin, whether nodes would pass the whole on, and why not.
//!
//! `verify-transaction <file of the transaction> <file of the transactions that it spends>...`: in hexadecimal, one a line.

use std::io::Write;
use std::process::ExitCode;

use bitcoin2050_script::SignatureVerifier;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/relay.rs"]
mod relay;
#[path = "../shared/transactions.rs"]
mod transactions;
mod verdicts;
use transactions::{coins_of, read_one, read_transactions};
use verdicts::{Verdict, judge, judge_the_whole};

/// Ends with 1 when an input is not valid, or would not be relayed.
fn main() -> ExitCode {
    command::run(|words| {
        let [file, earlier_files @ ..] = words else {
            return Err(
                "usage: verify-transaction <transaction> <transactions that it spends>...".into()
            );
        };
        let transaction = read_one(file)?;
        let mut earlier = Vec::new();
        for file in earlier_files {
            earlier.extend(read_transactions(file)?);
        }
        let coins = coins_of(&transaction, &earlier)?;
        let verdicts = judge(&SignatureVerifier::new(), &transaction, &coins)?;
        for (input, verdict) in verdicts.iter().enumerate() {
            writeln!(command::screen(), "input {input}: {verdict}")?;
        }
        let of_the_whole = judge_the_whole(&transaction, &coins);
        for verdict in &of_the_whole {
            writeln!(command::screen(), "the whole: {verdict}")?;
        }
        let is_valid =
            verdicts.iter().chain(&of_the_whole).all(|verdict| *verdict == Verdict::Valid);
        Ok(if is_valid { ExitCode::SUCCESS } else { ExitCode::FAILURE })
    })
}

#[cfg(test)]
mod tests;
