//! Transactions read from files, and the coins that they spend.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;

use bitcoin2050_primitives::{Transaction, hex};
use bitcoin2050_script::SpentOutput;

/// One transaction a line, in hexadecimal, as a node gives them with `getrawtransaction`.
pub fn read_transactions(file: &str) -> Result<Vec<Transaction>, String> {
    let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    let mut transactions = Vec::new();
    for (number, line) in (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty()) {
        let bytes = hex::decode(line.trim()).map_err(|error| error.to_string());
        let transaction = bytes
            .and_then(|bytes| Transaction::decode_exact(&bytes).map_err(|error| error.to_string()));
        transactions.push(transaction.map_err(|error| {
            format!("{file}, line {number}: this is not a transaction: {error}")
        })?);
    }
    Ok(transactions)
}

/// The transaction of a file that holds one, and no other.
pub fn read_one(file: &str) -> Result<Transaction, String> {
    let mut transactions = read_transactions(file)?;
    match (transactions.pop(), transactions.len()) {
        (Some(transaction), 0) => Ok(transaction),
        (None, _) => Err(format!("{file}: there is no transaction in it")),
        (Some(_), others) => Err(format!("{file}: it holds {} transactions, give one", others + 1)),
    }
}

/// The coin of each input, in order, read in the transaction that made it. Never believe an amount that somebody gives you: an
/// old signature does not cover the amount that it spends, and the fee would be wrong.
pub fn coins_of(
    transaction: &Transaction,
    earlier: &[Transaction],
) -> Result<Vec<SpentOutput>, Box<dyn Error>> {
    let mut coins = Vec::new();
    for input in &transaction.inputs {
        let origin = &input.previous_output;
        let parent = earlier.iter().find(|parent| parent.txid() == origin.txid);
        let parent = parent.ok_or_else(|| format!("transaction {} is missing", origin.txid))?;
        let output = parent.outputs.get(usize::try_from(origin.output_index)?);
        let output = output.ok_or("it spends an output that does not exist")?;
        coins.push(SpentOutput::try_from(output)?);
    }
    Ok(coins)
}
