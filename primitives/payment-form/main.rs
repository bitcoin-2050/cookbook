//! Checks what a customer types or scans in a "pay to" field: an address, or a `bitcoin:` link with its amount.
//!
//! `payment-form <text>`. It says what will be paid and to whom, or what is wrong, in words for the customer.

use std::io::Write;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod payment;
use payment::{Payment, read_payment};

fn main() -> ExitCode {
    command::run(|words| {
        let [typed] = words else {
            return Err("usage: payment-form <address or link>".into());
        };
        let (said, code) = match read_payment(typed) {
            Ok(Payment { address, amount: Some(amount), .. }) => {
                (format!("pay {amount} to {address}"), ExitCode::SUCCESS)
            }
            Ok(Payment { address, amount: None, .. }) => {
                (format!("pay {address}, no amount was asked"), ExitCode::SUCCESS)
            }
            // These words are for the customer: show them beside the field.
            Err(advice) => (advice, ExitCode::FAILURE),
        };
        writeln!(command::screen(), "{said}")?;
        Ok(code)
    })
}

#[cfg(test)]
mod tests;
