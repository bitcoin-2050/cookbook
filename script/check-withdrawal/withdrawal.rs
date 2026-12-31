//! A last look at a withdrawal, by a program that did not build it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_primitives::address::{AddressPrefixes, decode_destination};
use bitcoin2050_primitives::{SerializedAmount, Transaction};
use bitcoin2050_script::{
    InputError, SignatureVerifier, SpentOutput, TransactionDigests, VerificationFlags,
    verify_input_with_flags,
};

use crate::relay::{fee_of, refusal_of_every_block, refusal_of_input, refusals, total};

/// Below, a lock time is the height of a block; above, a number of seconds since 1970 (BIP65).
const FIRST_DATE_SECONDS: u32 = 500_000_000;
/// Blocks tell the time late, by an hour or so (BIP113).
const LATE_SECONDS: u64 = 2 * 60 * 60;
/// Where an input says that it does not wait (BIP68), and what counts when it does.
const NO_WAIT: u32 = 1 << 31;
const WAIT_IN_TIME: u32 = 1 << 22;
const WAIT_MASK: u32 = 0xffff;
const FINAL_SEQUENCE: u32 = 0xffff_ffff;
/// Nobody pays a bitcoin of fee: whoever writes that thought in satoshis.
const LARGEST_SENSIBLE_FEE_SATS: i64 = 100_000_000;

/// What was asked for.
pub struct Order {
    pub largest_fee: SerializedAmount,
    pub outputs: Vec<Expected>,
}

/// An address that the withdrawal may pay.
pub struct Expected {
    pub address: String,
    script: Vec<u8>,
    /// What a customer must receive. Nothing for an address of ours: it takes the change.
    amount: Option<SerializedAmount>,
}

/// Where the chain is now.
pub struct Now {
    /// The height of the last block.
    pub height: u32,
    /// Since 1970.
    pub seconds: u64,
}

pub struct Verdict {
    /// Nothing when the outputs take more than the inputs bring.
    pub fee: Option<SerializedAmount>,
    /// One sentence for each. None of them: it can leave.
    pub faults: Vec<String>,
}

/// Looks at the signatures, the outputs, the fee, the dates, and what nodes ask before they pass a transaction on. `coins` are those
/// that the inputs spend, in order.
pub fn check(
    withdrawal: &Transaction,
    coins: &[SpentOutput],
    order: &Order,
    now: &Now,
) -> Result<Verdict, Box<dyn Error>> {
    let mut faults = faults_of_signatures(withdrawal, coins)?;
    faults.extend(faults_of_outputs(withdrawal, &order.outputs));
    faults.extend(faults_of_dates(withdrawal, now));
    let fee = fee_of(withdrawal, coins);
    if let Some(paid) = fee.filter(|paid| *paid > order.largest_fee) {
        let largest = order.largest_fee.to_decimal();
        faults.push(format!("its fee is {}, more than {largest}", paid.to_decimal()));
    }
    if let Some(why) = refusal_of_every_block(withdrawal, coins) {
        faults.push(format!("no block would take it: {why}"));
        return Ok(Verdict { fee, faults });
    }
    faults.extend(refusals(withdrawal, coins).iter().map(|why| not_relayed(why)));
    Ok(Verdict { fee, faults })
}

impl Order {
    /// The largest fee, then `address=amount` for each customer, then our own addresses. Amounts are in bitcoins.
    pub fn read(largest_fee: &str, outputs: &[&str]) -> Result<Self, String> {
        let largest = amount(largest_fee)?;
        if largest.0 >= LARGEST_SENSIBLE_FEE_SATS {
            return Err(format!("{largest_fee}: the largest fee is in bitcoins, such as 0.0001"));
        }
        let mut expected: Vec<Expected> = Vec::new();
        for output in outputs {
            let output = Expected::read(output)?;
            // Two withdrawals of one customer: both amounts must be there.
            match expected.iter_mut().find(|known| known.script == output.script) {
                Some(known) => known.amount = sum_of(known.amount, output.amount)?,
                None => expected.push(output),
            }
        }
        Ok(Self { largest_fee: largest, outputs: expected })
    }
}

impl Expected {
    fn read(text: &str) -> Result<Self, String> {
        let (address, sum) = match text.split_once('=') {
            Some((address, sum)) => (address, Some(amount(sum)?)),
            None => (text, None),
        };
        let prefixes = AddressPrefixes::of_address(address);
        let prefixes = prefixes.ok_or_else(|| format!("{address} is not an address"))?;
        let destination = decode_destination(address, &prefixes)
            .map_err(|error| format!("{address}: {error}"))?;
        Ok(Self { address: address.to_owned(), script: destination.script_pubkey(), amount: sum })
    }
}

fn amount(text: &str) -> Result<SerializedAmount, String> {
    text.parse().map_err(|error| format!("{text}: {error}"))
}

fn sum_of(
    one: Option<SerializedAmount>,
    other: Option<SerializedAmount>,
) -> Result<Option<SerializedAmount>, String> {
    let (Some(one), Some(other)) = (one, other) else {
        return Err("an address is both ours and that of a customer".to_owned());
    };
    let sum = one.0.checked_add(other.0).ok_or("the amounts are too large")?;
    Ok(Some(SerializedAmount(sum)))
}

fn faults_of_signatures(
    withdrawal: &Transaction,
    coins: &[SpentOutput],
) -> Result<Vec<String>, Box<dyn Error>> {
    let mut faults = Vec::new();
    let verifier = SignatureVerifier::new();
    let digests = TransactionDigests::new(withdrawal, coins)?;
    for (input, spends) in withdrawal.inputs.iter().enumerate() {
        // The rules of relay: what a block takes and nodes do not pass on would not leave either.
        let verdict =
            verify_input_with_flags(&verifier, &digests, input, VerificationFlags::STANDARD);
        match verdict {
            Ok(()) => {
                let why = refusal_of_input(spends, &coins[input]);
                faults.extend(why.map(|why| format!("input {input}: {}", not_relayed(why))));
            }
            Err(InputError::Script(error)) => {
                faults.push(format!("input {input}: {}", error.explanation()));
            }
            Err(other) => return Err(other.into()),
        }
    }
    Ok(faults)
}

fn not_relayed(why: &str) -> String {
    format!("the nodes would not relay it: {why}")
}

fn faults_of_outputs(withdrawal: &Transaction, expected: &[Expected]) -> Vec<String> {
    let mut faults = Vec::new();
    for (index, output) in withdrawal.outputs.iter().enumerate() {
        if !expected.iter().any(|expected| output.script_pubkey == expected.script) {
            let sum = output.value.to_decimal();
            faults.push(format!("output {index}: {sum} goes to an address that nobody asked for"));
        }
    }
    for Expected { address, script, amount } in expected {
        let paid = withdrawal.outputs.iter().filter(|output| output.script_pubkey == *script);
        let paid = total(paid.map(|output| output.value));
        if let Some(amount) = amount.filter(|amount| paid != Some(*amount)) {
            let paid = paid.map_or("too much".to_owned(), SerializedAmount::to_decimal);
            faults.push(format!("{address} receives {paid}, not {}", amount.to_decimal()));
        }
    }
    faults
}

/// A signed transaction may say that it waits. A node refuses it until then.
fn faults_of_dates(withdrawal: &Transaction, now: &Now) -> Vec<String> {
    let mut faults = Vec::new();
    let date = withdrawal.lock_time;
    // The date counts only when one input at least is not final.
    if withdrawal.inputs.iter().any(|input| input.sequence != FINAL_SEQUENCE) {
        if date < FIRST_DATE_SECONDS && date > now.height {
            faults.push(format!("it cannot leave before block {date}, and this is {}", now.height));
        }
        if date >= FIRST_DATE_SECONDS && u64::from(date) + LATE_SECONDS > now.seconds {
            faults.push(format!("it cannot leave before {date} seconds after 1970"));
        }
    }
    for (input, spends) in withdrawal.inputs.iter().enumerate() {
        let count = spends.sequence & WAIT_MASK;
        // Nodes read the version without a sign: below zero, it is a large one.
        let version = withdrawal.version.cast_unsigned();
        if version >= 2 && spends.sequence & NO_WAIT == 0 && count > 0 {
            let unit =
                if spends.sequence & WAIT_IN_TIME == 0 { "blocks" } else { "times 512 seconds" };
            faults
                .push(format!("input {input}: its coin must be {count} {unit} old, ask your node"));
        }
    }
    faults
}
