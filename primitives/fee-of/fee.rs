//! The fee of a transaction, which it does not say: what its inputs hold, less what its outputs pay.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;

use bitcoin2050_primitives::{Block, SerializedAmount, Transaction, Txid, hex};

/// The transactions that may hold what is spent, by their name.
pub type Earlier = HashMap<Txid, Transaction>;

/// The fee, `fee.0` in satoshis. Each amount is read in the transaction that made the coin: its name is the hash of its bytes, so
/// nobody can lie about it.
pub fn fee_of(
    transaction: &Transaction,
    earlier: &Earlier,
) -> Result<SerializedAmount, Box<dyn Error>> {
    if transaction.is_coinbase() {
        return Err("it is the first of its block: it takes the fees, and pays none".into());
    }
    let mut fee_sats: i128 = 0;
    for input in &transaction.inputs {
        let origin = &input.previous_output;
        let parent = earlier.get(&origin.txid);
        let parent = parent.ok_or_else(|| format!("transaction {} is missing", origin.txid))?;
        let output = parent.outputs.get(usize::try_from(origin.output_index)?);
        let output = output.ok_or("it spends an output that does not exist")?;
        fee_sats += i128::from(output.value.0);
    }
    for output in &transaction.outputs {
        fee_sats -= i128::from(output.value.0);
    }
    if fee_sats < 0 {
        return Err("it pays more than it spends: no block can hold it".into());
    }
    Ok(SerializedAmount(fee_sats.try_into()?))
}

/// In satoshis for each virtual byte: what miners compare.
pub fn rate_of(fee: SerializedAmount, transaction: &Transaction) -> f64 {
    fee.0 as f64 / transaction.virtual_size_vbytes() as f64
}

/// A transaction alone, or all those of a block, in hexadecimal.
pub fn transactions_in(hexadecimal: &str) -> Result<Vec<Transaction>, Box<dyn Error>> {
    let bytes = hex::decode(hexadecimal.trim())?;
    match Transaction::decode_exact(&bytes) {
        Ok(transaction) => Ok(vec![transaction]),
        Err(refusal) => {
            let block = Block::decode_exact(&bytes);
            Ok(block.map_err(|_not_a_block_either| refusal)?.transactions)
        }
    }
}
