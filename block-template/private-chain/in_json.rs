//! A block, a transaction and a coin in JSON, with the names and the numbers of a node.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_consensus::difficulty_of;
use bitcoin2050_primitives::address::{Destination, encode_destination};
use bitcoin2050_primitives::{
    Block, BlockHash, ChainWork, Transaction, TransactionEncoding, TransactionInput, hex,
};
use serde_json::{Value, json};

use crate::addresses::NETWORK;

const SATS_PER_BITCOIN: f64 = 100_000_000.0;
const OP_RETURN: u8 = 0x6a;
const OP_CHECKSIG: u8 = 0xac;
const OP_CHECKMULTISIG: u8 = 0xae;

/// What a block does not say of itself.
pub struct Place {
    pub height: u32,
    pub tip_height: u32,
    /// The middle time of the last eleven blocks, this one included.
    pub median_time: u32,
    pub next: Option<BlockHash>,
}

/// How much of the transactions a block shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Names,
    Whole,
}

pub fn block(block: &Block, place: &Place, detail: Detail) -> Value {
    let header = &block.header;
    let names = |transaction: &Transaction| json!(transaction.txid().to_string());
    let transactions: Vec<Value> = match detail {
        Detail::Names => block.transactions.iter().map(names).collect(),
        Detail::Whole => block.transactions.iter().map(transaction).collect(),
    };
    // Every block of this network is as hard to find as the others.
    let work = ChainWork::of_target(header.bits).hashes() * (u128::from(place.height) + 1);
    let mut shown = json!({
        "hash": block.block_hash().to_string(),
        "confirmations": place.tip_height + 1 - place.height,
        "height": place.height,
        "version": header.version,
        "versionHex": format!("{:08x}", header.version),
        "merkleroot": header.merkle_root.to_string(),
        "time": header.time,
        "mediantime": place.median_time,
        "nonce": header.nonce,
        "bits": format!("{:08x}", header.bits),
        "difficulty": difficulty_of(header.bits),
        "chainwork": format!("{work:064x}"),
        "nTx": block.transactions.len(),
        "strippedsize": block.base_size_bytes(),
        "size": block.total_size_bytes(),
        "weight": block.weight_units(),
        "tx": transactions,
    });
    if place.height > 0 {
        shown["previousblockhash"] = json!(header.previous_block_hash.to_string());
    }
    if let Some(next) = place.next {
        shown["nextblockhash"] = json!(next.to_string());
    }
    shown
}

fn transaction(transaction: &Transaction) -> Value {
    let outputs = (0_u32..).zip(&transaction.outputs).map(|(index, output)| {
        let sats = output.value.0.unsigned_abs(); // it was accepted: never below 0
        json!({ "value": bitcoins(sats), "n": index, "scriptPubKey": script(&output.script_pubkey) })
    });
    json!({
        "txid": transaction.txid().to_string(),
        "hash": transaction.wtxid().to_string(),
        "version": transaction.version,
        "size": transaction.encoded_size_bytes(TransactionEncoding::WithWitness),
        "vsize": transaction.virtual_size_vbytes(),
        "weight": transaction.weight_units(),
        "locktime": transaction.lock_time,
        "vin": transaction.inputs.iter().map(|each| input(each, transaction)).collect::<Vec<_>>(),
        "vout": outputs.collect::<Vec<_>>(),
        "hex": hex::encode(&transaction.encode(TransactionEncoding::WithWitness)),
    })
}

fn input(input: &TransactionInput, transaction: &Transaction) -> Value {
    let mut shown = json!({ "sequence": input.sequence });
    if transaction.is_coinbase() {
        shown["coinbase"] = json!(hex::encode(&input.script_sig));
    } else {
        shown["txid"] = json!(input.previous_output.txid.to_string());
        shown["vout"] = json!(input.previous_output.output_index);
        shown["scriptSig"] = json!({ "hex": hex::encode(&input.script_sig) });
    }
    let witness: Vec<String> = input.witness.items().map(hex::encode).collect();
    if !witness.is_empty() {
        shown["txinwitness"] = json!(witness);
    }
    shown
}

/// A script, with its address when it has one.
pub fn script(script: &[u8]) -> Value {
    let mut shown = json!({ "hex": hex::encode(script) });
    let destination = Destination::of_script(script);
    shown["type"] = json!(match &destination {
        Some(Destination::PublicKeyHash(_)) => "pubkeyhash",
        Some(Destination::ScriptHash(_)) => "scripthash",
        Some(Destination::WitnessV0KeyHash(_)) => "witness_v0_keyhash",
        Some(Destination::WitnessV0ScriptHash(_)) => "witness_v0_scripthash",
        Some(Destination::WitnessV1Taproot(_)) => "witness_v1_taproot",
        Some(Destination::Anchor) => "anchor",
        Some(Destination::WitnessUnknown(_)) => "witness_unknown",
        None if script.first() == Some(&OP_RETURN) => "nulldata",
        // What no node knows was refused: only a key in clear, or several, are left.
        None if script.last() == Some(&OP_CHECKSIG) => "pubkey",
        None if script.last() == Some(&OP_CHECKMULTISIG) => "multisig",
        None => "nonstandard",
    });
    if let Some(destination) = destination {
        shown["address"] = json!(encode_destination(&destination, NETWORK));
    }
    shown
}

pub fn bitcoins(sats: u64) -> f64 {
    sats as f64 / SATS_PER_BITCOIN
}
