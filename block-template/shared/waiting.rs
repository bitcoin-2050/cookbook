//! The transactions that wait for a block, in the order that pays the most.

#![allow(dead_code, reason = "each recipe takes what it needs")]

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::sync::Arc;

use bitcoin2050_block_template::graph::TransactionGraph;
use bitcoin2050_block_template::{ChunkSource, MempoolEntry, MiningChunk, MissingEntry};
use bitcoin2050_primitives::{Block, OutPoint, Transaction, Txid};
use bitcoin2050_script::SpentOutput;

/// A transaction of this version promises to stay small, and has one child at most while it waits (BIP431).
pub const SMALL_VERSION: i32 = 3;
/// What checking a signature counts for, in bytes: a transaction with too many of them is taken for a larger one.
const UNITS_PER_SIGNATURE: u64 = 20;
const UNITS_PER_VBYTE: u64 = 4;

#[derive(Default)]
pub struct Waiting {
    graph: TransactionGraph,
    entries: HashMap<Txid, Arc<MempoolEntry>>,
    /// Each coin that they spend, and which one spends it.
    spenders: HashMap<OutPoint, Txid>,
}

impl ChunkSource for Waiting {
    fn chunks_in_mining_order(&self) -> impl Iterator<Item = Result<MiningChunk, MissingEntry>> {
        self.graph.mining_chunks(|txid| self.entries.get(txid).cloned())
    }
}

impl Waiting {
    pub fn count(&self) -> usize {
        self.entries.len()
    }

    pub fn txids(&self) -> impl Iterator<Item = &Txid> {
        self.entries.keys()
    }

    pub fn has(&self, txid: &Txid) -> bool {
        self.entries.contains_key(txid)
    }

    /// Whether one that waits spends this coin.
    pub fn spends(&self, coin: &OutPoint) -> bool {
        self.spenders.contains_key(coin)
    }

    /// What one that waits pays, for another one that spends it at once.
    pub fn output(&self, coin: &OutPoint) -> Option<SpentOutput> {
        let transaction = &self.entries.get(&coin.txid)?.transaction;
        let output = transaction.outputs.get(usize::try_from(coin.output_index).ok()?)?;
        SpentOutput::try_from(output).ok()
    }

    /// Adds a transaction, given as nodes send it, with what each of its inputs spends. A transaction comes after those that it spends.
    pub fn add(&mut self, bytes: Vec<u8>, spent: &[SpentOutput]) -> Result<Txid, Box<dyn Error>> {
        self.insert(Arc::new(MempoolEntry::from_bytes(bytes, spent)?))
    }

    fn insert(&mut self, entry: Arc<MempoolEntry>) -> Result<Txid, Box<dyn Error>> {
        let txid = entry.identifiers.txid;
        let transaction = Arc::clone(&entry.transaction);
        let inputs = transaction.inputs.iter().map(|input| input.previous_output);
        let parents: Vec<Txid> =
            inputs.clone().map(|coin| coin.txid).filter(|parent| self.has(parent)).collect();
        self.graph.add_transaction(txid, entry.fee_and_weight()?, &parents)?;
        self.spenders.extend(inputs.map(|coin| (coin, txid)));
        self.entries.insert(txid, entry);
        Ok(txid)
    }

    /// Those that wait, and whose outputs this one spends.
    pub fn parents_of(&self, transaction: &Transaction) -> Vec<&Transaction> {
        let txids: HashSet<Txid> =
            transaction.inputs.iter().map(|input| input.previous_output.txid).collect();
        let entries = txids.iter().filter_map(|txid| self.entries.get(txid));
        entries.map(|entry| &*entry.transaction).collect()
    }

    /// The size for which it must pay: that of its bytes, or of its signatures when they take longer to check.
    pub fn vbytes_of(&self, txid: &Txid) -> u64 {
        let units = self
            .entries
            .get(txid)
            .map(|entry| entry.weight.value().max(entry.sigop_cost.value() * UNITS_PER_SIGNATURE));
        units.unwrap_or(0).div_ceil(UNITS_PER_VBYTE)
    }

    /// In how many groups these are. Those of a group spend one another.
    pub fn group_count(&self, txids: &[Txid]) -> usize {
        let groups: HashSet<_> =
            txids.iter().filter_map(|txid| self.graph.cluster_of(txid)).collect();
        groups.len()
    }

    /// Those that cannot wait beside this one: they spend a coin that it spends, or what one of them pays. Or its parent has version 3, and has
    /// another child already.
    pub fn in_the_way_of(&self, newcomer: &Transaction) -> Vec<Txid> {
        let coins = newcomer.inputs.iter().map(|input| &input.previous_output);
        let mut to_look_at: Vec<Txid> =
            coins.filter_map(|coin| self.spenders.get(coin).copied()).collect();
        if newcomer.version == SMALL_VERSION {
            let parents: Vec<Txid> =
                self.parents_of(newcomer).into_iter().map(Transaction::txid).collect();
            let children = parents.iter().flat_map(|parent| self.graph.children_of(parent));
            to_look_at.extend(children.filter(|child| !parents.contains(child)));
        }
        let mut found = Vec::new();
        while let Some(txid) = to_look_at.pop() {
            if !found.contains(&txid) {
                to_look_at.extend_from_slice(self.graph.children_of(&txid));
                found.push(txid);
            }
        }
        found
    }

    /// What these pay to the miner, in all.
    pub fn fees_of(&self, txids: &[Txid]) -> u64 {
        let entries = txids.iter().filter_map(|txid| self.entries.get(txid));
        entries.map(|entry| entry.fee.value()).sum()
    }

    /// All the others, apart: to try a change before it is made.
    pub fn without(&self, left_out: &[Txid]) -> Result<Self, Box<dyn Error>> {
        let mut others = Self::default();
        for chunk in self.chunks_in_mining_order() {
            for entry in chunk?.entries {
                if !left_out.contains(&entry.identifiers.txid) {
                    others.insert(entry)?;
                }
            }
        }
        Ok(others)
    }

    /// What this block holds waits no more.
    pub fn forget(&mut self, block: &Block) -> Result<(), Box<dyn Error>> {
        let mined: Vec<Txid> = block.transactions.iter().map(Transaction::txid).collect();
        self.remove(&mined)
    }

    /// Takes these out, for example those that a block refuses, and leaves the others.
    pub fn remove(&mut self, txids: &[Txid]) -> Result<(), Box<dyn Error>> {
        self.graph.remove_transactions(txids)?;
        for txid in txids {
            if let Some(entry) = self.entries.remove(txid) {
                for input in &entry.transaction.inputs {
                    self.spenders.remove(&input.previous_output);
                }
            }
        }
        Ok(())
    }
}
