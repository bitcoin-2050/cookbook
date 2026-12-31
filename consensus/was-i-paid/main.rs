//! Knows that a payment arrived, and under how many blocks, from headers of 80 bytes and a proof of a few hundred.
//!
//! `was-i-paid prove <blocks> <txid> <proof.json>` is for who has the blocks. `was-i-paid check <mainnet|testnet4|signet|regtest>
//! <headers> <transaction> <proof.json> <address> <counted.txt> [<blocks to wait for>]` is for who has nearly nothing, a phone for
//! instance. Each payment counts once: the program writes it in the last file. Blocks, headers and transactions are in hexadecimal, one a
//! line, from the first block of the network. The proof is that of Electrum servers.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::{Block, MerkleProof, Transaction, Txid, hex};
use serde_json::{Value, json};

#[path = "../shared/checked_chain.rs"]
mod checked_chain;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/whole_file.rs"]
mod whole_file;
use checked_chain::{CheckedChain, now, parameters_of, read_headers};
use whole_file::write_whole;

mod counted;
mod payment;
use counted::count_once;
use payment::Payment;

const USAGE: &str = "usage: was-i-paid prove <blocks> <txid> <proof.json> | was-i-paid check <network> <headers> <transaction> <proof.json> \
                     <address> <counted.txt> [<blocks to wait for>]";

fn main() -> ExitCode {
    command_line::ended("was-i-paid", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["prove", blocks, txid, file] => {
            let wanted = txid.parse().map_err(|error| format!("{txid}: {error}"))?;
            let proof = prove(&read(blocks)?, &wanted)?.to_string();
            if Path::new(file).exists() {
                return Err(format!("{file}: it is there already").into());
            }
            write_whole(Path::new(file), proof.as_bytes())?;
            Ok(writeln!(command_line::screen(), "{file} proves {txid}")?)
        }
        ["check", network, headers, transaction, proof, address, list, wait @ ..]
            if wait.len() < 2 =>
        {
            let wanted: usize = match wait {
                [blocks] => {
                    blocks.parse().map_err(|_| format!("`{blocks}` is not a number of blocks"))?
                }
                _ => 1,
            };
            let payment = Payment {
                transaction: read_transaction(transaction)?,
                proof: serde_json::from_str(&read(proof)?)
                    .map_err(|error| format!("{proof}: {error}"))?,
            };
            let headers = read_headers(Path::new(headers))?;
            let chain = CheckedChain::check_whole(headers, parameters_of(network)?, now()?)?;

            let received = payment.amount_to(address)?.to_decimal();
            let count = payment.confirmations(&chain)?;
            let blocks = if count == 1 { "1 block".to_owned() } else { format!("{count} blocks") };
            if count < wanted {
                let words = "not counted yet, look again when it is under";
                return Err(format!("{received} under {blocks}: {words} {wanted}").into());
            }
            // The last thing to do: from here on, whoever shows this payment again is refused.
            let note = format!("{received} {address}");
            count_once(Path::new(list), &payment.coins_to(address)?, &note)?;
            Ok(writeln!(command_line::screen(), "{address} received {received} under {blocks}")?)
        }
        _ => Err(USAGE.into()),
    }
}

fn read(file: &str) -> Result<String, String> {
    fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))
}

fn read_transaction(file: &str) -> Result<Transaction, String> {
    let bytes = hex::decode(read(file)?.trim()).ok();
    let transaction = bytes.and_then(|bytes| Transaction::decode_exact(&bytes).ok());
    transaction.ok_or_else(|| format!("{file}: not one transaction in hexadecimal"))
}

/// The place of a transaction in its block, and the hashes that lead from it to the header.
fn prove(blocks: &str, wanted: &Txid) -> Result<Value, Box<dyn Error>> {
    for (height, line) in blocks.lines().enumerate() {
        let not_a_block = |error: String| format!("line {}: {error}", height + 1);
        let bytes = hex::decode(line).map_err(|error| not_a_block(error.to_string()))?;
        let block = Block::decode_exact(&bytes).map_err(|error| not_a_block(error.to_string()))?;
        let txids: Vec<Txid> = block.transactions.iter().map(Transaction::txid).collect();
        let Some(position) = txids.iter().position(|txid| txid == wanted) else { continue };
        let proof = MerkleProof::for_item(&txids, position).ok_or("this block is too large")?;
        let siblings: Vec<String> = proof.siblings().iter().map(ToString::to_string).collect();
        return Ok(json!({ "block_height": height, "pos": position, "merkle": siblings }));
    }
    Err(format!("no block has the transaction {wanted}").into())
}

#[cfg(test)]
mod tests;
