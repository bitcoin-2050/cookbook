//! What a transaction spends and whom it pays, from its hexadecimal.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::{self, Display};

use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::{OutPoint, SerializedAmount, Transaction, Txid, hex};

pub struct Reading {
    /// The name of the transaction, the one to look for in an explorer.
    pub txid: Txid,
    /// What its fee is counted on.
    pub size_vbytes: u64,
    /// The coins that it spends. Nothing for the first transaction of a block, which makes new ones.
    pub spends: Vec<OutPoint>,
    pub pays: Vec<Paid>,
}

pub struct Paid {
    /// `amount.0` is in satoshis.
    pub amount: SerializedAmount,
    /// Nothing for an output that no address names, such as one that holds data.
    pub address: Option<String>,
}

/// Reads the transaction whole, or says where it stops making sense. The same bytes make another address on each network.
pub fn read_transaction(
    hexadecimal: &str,
    network: &AddressPrefixes,
) -> Result<Reading, Box<dyn Error>> {
    let transaction = Transaction::decode_exact(&hex::decode(hexadecimal.trim())?)?;
    let mut reading = Reading {
        txid: transaction.txid(),
        size_vbytes: transaction.virtual_size_vbytes(),
        spends: Vec::new(),
        pays: Vec::new(),
    };
    if !transaction.is_coinbase() {
        reading.spends = transaction.inputs.iter().map(|input| input.previous_output).collect();
    }
    for output in &transaction.outputs {
        let destination = Destination::of_script(&output.script_pubkey);
        let address = destination.map(|destination| encode_destination(&destination, network));
        reading.pays.push(Paid { amount: output.value, address });
    }
    Ok(reading)
}

impl Display for Reading {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "transaction {}", self.txid)?;
        writeln!(formatter, "{} vbytes", self.size_vbytes)?;
        if self.spends.is_empty() {
            writeln!(formatter, "it makes new bitcoins: its input spends nothing")?;
        }
        for coin in &self.spends {
            writeln!(formatter, "spends output {} of {}", coin.output_index, coin.txid)?;
        }
        for Paid { amount, address } in &self.pays {
            let receiver = address.as_deref().unwrap_or("a script that has no address");
            writeln!(formatter, "pays {amount} to {receiver}")?;
        }
        Ok(())
    }
}
