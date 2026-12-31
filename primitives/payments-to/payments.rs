//! The payments that blocks make to an address.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_primitives::address::{AddressError, AddressPrefixes, decode_destination};
use bitcoin2050_primitives::{Block, BlockIntegrity, SerializedAmount, Txid, hex};

pub struct Payment {
    pub txid: Txid,
    /// `amount.0` is in satoshis.
    pub amount: SerializedAmount,
}

/// The script that outputs hold when they pay `address`, of any network. Ask for it once: comparing bytes is all that is left.
pub fn script_of(address: &str) -> Result<Vec<u8>, AddressError> {
    let network = AddressPrefixes::of_address(address).unwrap_or(AddressPrefixes::MAINNET);
    Ok(decode_destination(address, &network)?.script_pubkey())
}

/// A block as a node gives it, with `getblock <hash> 0`.
pub fn read_block(hexadecimal: &str) -> Result<Block, Box<dyn Error>> {
    let block = Block::decode_exact(&hex::decode(hexadecimal.trim())?)?;
    // One bit changed in an amount makes another amount: the header knows it, through the hash of every transaction.
    if block.integrity() == BlockIntegrity::OtherTransactions {
        return Err("a transaction of this block is damaged".into());
    }
    Ok(block)
}

/// What this block pays to that script, one entry for each output.
pub fn payments_to(script: &[u8], block: &Block) -> Vec<Payment> {
    let mut payments = Vec::new();
    for transaction in &block.transactions {
        for output in &transaction.outputs {
            if output.script_pubkey == *script {
                payments.push(Payment { txid: transaction.txid(), amount: output.value });
            }
        }
    }
    payments
}
