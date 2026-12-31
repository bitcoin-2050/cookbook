//! Checks a withdrawal before it leaves: every signature, each address and amount, the change, the fee, the dates, and whether nodes
//! would pass it on.
//!
//! `check-withdrawal <transaction> <transactions that it spends> <last block> <largest fee> <address>=<amount>... [address of ours]...`.
//! The two files are in hexadecimal, one transaction a line; the last block is its height, and the amounts are in bitcoins. What goes to
//! no address of the list is a fault.

use std::io::Write;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/relay.rs"]
mod relay;
#[path = "../shared/transactions.rs"]
mod transactions;
mod withdrawal;
use transactions::{coins_of, read_one, read_transactions};
use withdrawal::{Now, Order, check};

/// Ends with 1 when it must not leave.
fn main() -> ExitCode {
    command::run(|words| {
        let [transaction, earlier, height, largest_fee, outputs @ ..] = words else {
            return Err("usage: check-withdrawal <transaction> <transactions that it spends> \
                        <last block> <largest fee> <address>=<amount>... [address of ours]..."
                .into());
        };
        let withdrawal = read_one(transaction)?;
        let coins = coins_of(&withdrawal, &read_transactions(earlier)?)?;
        let order = Order::read(largest_fee, outputs)?;
        let height =
            height.parse().map_err(|_| format!("{height}: give the height of the last block"))?;
        let now = Now { height, seconds: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() };

        let verdict = check(&withdrawal, &coins, &order, &now)?;
        for fault in &verdict.faults {
            writeln!(command::screen(), "{fault}")?;
        }
        let Some(fee) = verdict.fee.filter(|_| verdict.faults.is_empty()) else {
            writeln!(command::screen(), "DO NOT SEND it")?;
            return Ok(ExitCode::FAILURE);
        };
        let txid = withdrawal.txid();
        writeln!(command::screen(), "{txid} can leave, its fee is {}", fee.to_decimal())?;
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
mod tests;
