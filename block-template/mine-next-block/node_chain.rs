//! The chain and the waiting transactions of a real node, as the next block needs them.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;

use bitcoin2050_block_template::{ChainTip, Coin, TemplateChain};
use bitcoin2050_consensus::{AncestorHeader, BlockHeight, HeaderAncestry, NetworkParameters};
use bitcoin2050_primitives::{BlockHeader, OutPoint, Transaction, hex};
use bitcoin2050_script::SpentOutput;
use serde_json::Value;

use crate::waiting::Waiting;

const SATS_PER_BITCOIN: f64 = 100_000_000.0;

/// A question to the node, and its answer.
pub type Ask<'node> = &'node dyn Fn(&[&str]) -> Result<String, Box<dyn Error>>;

/// The chain of the node, asked as the template needs it.
pub struct NodeChain<'node> {
    ask: Ask<'node>,
    pub tip: ChainTip,
    headers: RefCell<HashMap<u32, BlockHeader>>,
}

impl<'node> NodeChain<'node> {
    pub fn read(ask: Ask<'node>) -> Result<NodeChain<'node>, Box<dyn Error>> {
        let height: u32 = ask(&["getblockcount"])?.parse()?;
        let block_hash = ask(&["getblockhash", &height.to_string()])?.parse()?;
        let tip = ChainTip { height, block_hash };
        Ok(NodeChain { ask, tip, headers: RefCell::default() })
    }

    /// Asked for the last 2,016 headers at most: each is asked of the node once.
    fn header(&self, height: BlockHeight) -> Option<BlockHeader> {
        let height = height.value();
        if height > self.tip.height {
            return None;
        }
        if let Some(known) = self.headers.borrow().get(&height) {
            return Some(*known);
        }
        let block_hash = (self.ask)(&["getblockhash", &height.to_string()]).ok()?;
        let header = (self.ask)(&["getblockheader", &block_hash, "false"]).ok()?;
        let header = BlockHeader::decode_exact(&hex::decode(&header).ok()?).ok()?;
        self.headers.borrow_mut().insert(height, header);
        Some(header)
    }
}

impl HeaderAncestry for NodeChain<'_> {
    fn header_at(&self, height: BlockHeight) -> Option<AncestorHeader> {
        self.header(height).as_ref().map(AncestorHeader::from)
    }
}

impl TemplateChain for NodeChain<'_> {
    fn network(&self) -> &'static NetworkParameters {
        &NetworkParameters::REGTEST
    }

    fn tip(&self) -> ChainTip {
        self.tip
    }

    fn version_at(&self, height: BlockHeight) -> Option<i32> {
        self.header(height).map(|header| header.version)
    }

    fn unspent_coin(&self, outpoint: &OutPoint) -> Option<Coin> {
        let (txid, index) = (outpoint.txid.to_string(), outpoint.output_index.to_string());
        // `false`: what the waiting transactions spend is still unspent in the chain.
        let answer = (self.ask)(&["gettxout", &txid, &index, "false"]).ok()?;
        let coin: Value = serde_json::from_str(&answer).ok()?;
        let confirmations = u32::try_from(coin["confirmations"].as_u64()?).ok()?;
        Some(Coin {
            height: self.tip.height + 1 - confirmations,
            is_coinbase: coin["coinbase"].as_bool()?,
            amount_sats: sats_of(&coin["value"])?,
            script_pubkey: hex::decode(coin["scriptPubKey"]["hex"].as_str()?).ok()?.into(),
        })
    }
}

/// A node writes amounts in bitcoins, with eight digits.
#[expect(clippy::cast_sign_loss, reason = "an amount is never below zero")]
fn sats_of(bitcoins: &Value) -> Option<u64> {
    Some((bitcoins.as_f64()? * SATS_PER_BITCOIN).round() as u64)
}

/// Every transaction that waits in the node.
pub fn read_waiting(ask: Ask<'_>, chain: &NodeChain<'_>) -> Result<Waiting, Box<dyn Error>> {
    let listed: Value = serde_json::from_str(&ask(&["getrawmempool", "true"])?)?;
    let listed = listed.as_object().ok_or("this is not a list of transactions")?;
    let mut txids: Vec<_> = listed.iter().collect();
    // A parent always has fewer ancestors than its child: it is added first.
    txids.sort_by_key(|(_, details)| details["ancestorcount"].as_u64());

    let mut waiting = Waiting::default();
    for (txid, _) in txids {
        let bytes = hex::decode(&ask(&["getrawtransaction", txid])?)?;
        add(&mut waiting, chain, bytes).map_err(|error| format!("{txid}: {error}"))?;
    }
    Ok(waiting)
}

/// Adds one transaction, with what it spends: a coin of the chain, or what another one that waits pays.
pub fn add(
    waiting: &mut Waiting,
    chain: &NodeChain<'_>,
    bytes: Vec<u8>,
) -> Result<(), Box<dyn Error>> {
    let mut spent = Vec::new();
    for input in &Transaction::decode_exact(&bytes)?.inputs {
        let outpoint = &input.previous_output;
        let coin = waiting.output(outpoint).or_else(|| {
            let coin = chain.unspent_coin(outpoint)?;
            let script_pubkey = coin.script_pubkey.to_vec();
            Some(SpentOutput { amount_sats: coin.amount_sats, script_pubkey })
        });
        spent.push(coin.ok_or("it spends an unknown coin")?);
    }
    waiting.add(bytes, &spent)?;
    Ok(())
}
