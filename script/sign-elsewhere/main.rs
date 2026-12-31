//! Signs a payment with a key that stays in its safe: tells the safe what to sign, then puts its signatures in the payment.
//!
//! `sign-elsewhere hashes <transaction> <transactions that it spends> <public key>...` gives 32 bytes to sign for each input.
//! `sign-elsewhere attach <transaction> <transactions that it spends> <public key>:<signature>...` gives the signed transaction.
//!
//! Everything is in hexadecimal, with one key for each input, in order. The safe is any device or service that signs 32 bytes with
//! ECDSA on the curve secp256k1. The coins are those of segwit addresses, `bc1q…`, or `3…` around one.

use std::error::Error;
use std::io::Write;
use std::process::ExitCode;

use bitcoin2050_primitives::{TransactionEncoding, hex};

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/relay.rs"]
mod relay;
mod safe;
#[path = "../shared/transactions.rs"]
mod transactions;
use safe::{Signed, attach, hashes_to_sign};
use transactions::{coins_of, read_one, read_transactions};

fn main() -> ExitCode {
    command::run(|words| {
        let [action @ ("hashes" | "attach"), transaction, earlier, signers @ ..] = words else {
            return Err("usage: sign-elsewhere hashes|attach <transaction> <transactions that it \
                        spends> <public key>[:<signature>]..."
                .into());
        };
        let transaction = read_one(transaction)?;
        let coins = coins_of(&transaction, &read_transactions(earlier)?)?;
        if signers.len() != coins.len() {
            return Err(format!("one key for each input: give {}", coins.len()).into());
        }
        if *action == "hashes" {
            let keys: Vec<Vec<u8>> =
                signers.iter().map(|key| bytes_of(key)).collect::<Result<_, _>>()?;
            for (input, hash) in hashes_to_sign(&transaction, &coins, &keys)?.iter().enumerate() {
                writeln!(command::screen(), "input {input}: {}", hex::encode(hash))?;
            }
        } else {
            let signed: Vec<Signed> =
                signers.iter().map(|signer| read_signed(signer)).collect::<Result<_, _>>()?;
            let transaction = attach(transaction, &coins, &signed)?;
            let bytes = transaction.encode(TransactionEncoding::WithWitness);
            writeln!(command::screen(), "{}", hex::encode(&bytes))?;
        }
        Ok(ExitCode::SUCCESS)
    })
}

/// `<public key>:<signature>`
fn read_signed(text: &str) -> Result<Signed, Box<dyn Error>> {
    let (key, signature) =
        text.split_once(':').ok_or_else(|| format!("{text}: its signature is missing"))?;
    Ok(Signed { key: bytes_of(key)?, signature: bytes_of(signature)? })
}

fn bytes_of(text: &str) -> Result<Vec<u8>, String> {
    hex::decode(text).map_err(|error| format!("{text}: {error}"))
}

#[cfg(test)]
mod tests;
