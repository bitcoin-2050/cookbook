//! A payment, and the proof that it is in a block of the chain.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_primitives::address::{AddressPrefixes, decode_destination};
use bitcoin2050_primitives::{
    Hash256, MerkleProof, SerializedAmount, Transaction, TransactionOutput, Txid,
};
use serde_json::Value;

use crate::checked_chain::CheckedChain;

/// What a server sends: the whole transaction, and its proof as Electrum servers write it.
pub struct Payment {
    pub transaction: Transaction,
    pub proof: Value,
}

impl Payment {
    /// The outputs that pay this address, each with its number.
    fn outputs_to(
        &self,
        address: &str,
    ) -> Result<Vec<(usize, &TransactionOutput)>, Box<dyn Error>> {
        let not_an_address = || format!("{address}: this is not an address");
        let prefixes = AddressPrefixes::of_address(address).ok_or_else(not_an_address)?;
        let destination = decode_destination(address, &prefixes)
            .map_err(|error| format!("{address}: {error}"))?;
        let script = destination.script_pubkey();
        let outputs = self.transaction.outputs.iter().enumerate();
        Ok(outputs.filter(|(_, output)| output.script_pubkey == script).collect())
    }

    /// The name of each of these outputs, which nothing changes: the transaction, and the number of the output.
    pub fn coins_to(&self, address: &str) -> Result<Vec<String>, Box<dyn Error>> {
        let (txid, outputs) = (self.transaction.txid(), self.outputs_to(address)?);
        Ok(outputs.iter().map(|(number, _)| format!("{txid}:{number}")).collect())
    }

    /// What the transaction pays to this address.
    pub fn amount_to(&self, address: &str) -> Result<SerializedAmount, Box<dyn Error>> {
        let ours = self.outputs_to(address)?;
        let mut amounts = ours.iter().map(|(_, output)| output.value.0);
        let satoshis = amounts.try_fold(0_i64, i64::checked_add);
        match satoshis {
            Some(satoshis) if satoshis > 0 => Ok(SerializedAmount(satoshis)),
            _ => Err(format!("this transaction pays nothing to {address}").into()),
        }
    }

    /// How many blocks would have to be made again to undo this payment. An error when the proof does not lead to a block of `chain`.
    pub fn confirmations(&self, chain: &CheckedChain) -> Result<usize, Box<dyn Error>> {
        let height = self.proof["block_height"].as_u64().ok_or("the proof has no block_height")?;
        let height = usize::try_from(height).map_err(|_| "no chain has such a block_height")?;
        let header = chain
            .headers
            .get(height)
            .ok_or_else(|| format!("the header of block {height} is not here yet"))?;

        // The hash of the transaction is computed here, from the whole of it, and never taken from who gives the proof.
        let (txid, proof) = (self.transaction.txid(), self.merkle_proof()?);
        if proof.root_from(&txid) != header.merkle_root {
            return Err(format!("the proof does not lead to block {height}").into());
        }
        if has_a_transaction_on_its_way(&txid, &proof) {
            return Err("this proof goes through another transaction: it is a trick".into());
        }
        Ok(chain.headers.len() - height)
    }

    fn merkle_proof(&self) -> Result<MerkleProof, Box<dyn Error>> {
        let position = self.proof["pos"].as_u64().ok_or("the proof has no pos")?;
        let siblings = self.proof["merkle"].as_array().ok_or("the proof has no merkle")?;
        let siblings: Result<_, _> =
            siblings.iter().map(|hash| hash.as_str().unwrap_or_default().parse()).collect();
        let siblings = siblings.map_err(|error| format!("a hash of the proof: {error}"))?;
        let proof = position.try_into().ok();
        let proof = proof.and_then(|position| MerkleProof::from_parts(position, siblings));
        Ok(proof.ok_or("no block has such a place")?)
    }
}

/// Two hashes side by side make 64 bytes, and so does the smallest transaction. A miner could put in a block one whose last half is the
/// hash of a payment that does not exist, and prove that payment. No two hashes of an honest proof read as a transaction.
pub fn has_a_transaction_on_its_way(txid: &Txid, proof: &MerkleProof) -> bool {
    let (mut hash, mut place) = (*txid.as_hash(), proof.position());
    for sibling in proof.siblings() {
        let (left, right) =
            if place.is_multiple_of(2) { (&hash, sibling) } else { (sibling, &hash) };
        let pair = [left.as_bytes().as_slice(), right.as_bytes()].concat();
        if Transaction::decode_exact(&pair).is_ok() {
            return true;
        }
        hash = Hash256::double_sha256(&pair);
        place /= 2;
    }
    false
}
