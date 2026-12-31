//! Computes the fee of a transaction, which it does not say: what its inputs hold, less what its outputs pay.
//!
//! `fee-of <file of the transaction> <file of what it spends>...`: hexadecimal, one transaction or one block a line, as a node
//! gives them with `getrawtransaction` and `getblock <hash> 0`.

use std::fs;
use std::io::Write;
use std::process::ExitCode;

use bitcoin2050_primitives::Transaction;

#[path = "../shared/command.rs"]
mod command;
mod fee;
use fee::{Earlier, fee_of, rate_of, transactions_in};

fn main() -> ExitCode {
    command::run(|words| {
        let [file, earlier_files @ ..] = words else {
            return Err("usage: fee-of <transaction> <file of what it spends>...".into());
        };
        let mut given = read_transactions(file)?;
        let transaction = given.pop().filter(|_| given.is_empty());
        let transaction = transaction.ok_or_else(|| format!("{file}: give one transaction"))?;
        let mut earlier = Earlier::new();
        for file in earlier_files {
            earlier.extend(read_transactions(file)?.into_iter().map(|each| (each.txid(), each)));
        }

        let fee = fee_of(&transaction, &earlier)?;
        writeln!(command::screen(), "fee: {fee}")?;
        let rate = rate_of(fee, &transaction);
        writeln!(command::screen(), "{rate:.2} satoshis per virtual byte")?;
        Ok(ExitCode::SUCCESS)
    })
}

fn read_transactions(file: &str) -> Result<Vec<Transaction>, String> {
    let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    let mut transactions = Vec::new();
    for (number, line) in (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty()) {
        let read = transactions_in(line).map_err(|error| format!("{file}, line {number}: {error}"));
        transactions.extend(read?);
    }
    Ok(transactions)
}

#[cfg(test)]
mod tests;
