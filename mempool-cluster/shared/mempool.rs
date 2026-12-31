//! The transactions that wait, read from what a node answers to `getrawmempool true`.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use bitcoin2050_mempool_cluster::{FeeAndWeight, FillBlockError, fill_block};
use serde_json::Value;

use crate::order::{Thing, best_that_fit};

/// A whole block, less what its header and its coinbase take.
pub const USUAL_ROOM_WEIGHT_UNITS: i64 = 3_992_000;
pub const WEIGHT_UNITS_PER_VIRTUAL_BYTE: i64 = 4;
const SATS_PER_BITCOIN: f64 = 100_000_000.0;
/// There will never be more: 21 million bitcoins. So no sum of fees goes beyond what an `i64` counts.
const ALL_THE_SATS: i128 = 2_100_000_000_000_000;

/// The transactions that wait. Each one brings its fee in satoshis, takes weight units, and needs those that it spends from.
#[derive(Default)]
pub struct Waiting {
    pub txids: Vec<String>,
    pub transactions: Vec<Thing>,
    places: HashMap<String, usize>,
}

impl Waiting {
    pub fn read(path: &Path) -> Result<Self, String> {
        let named = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let answer = fs::read(path).map_err(|error| named(&error))?;
        Self::from_answer(&answer).map_err(|error| named(&error))
    }

    pub fn from_answer(answer: &[u8]) -> Result<Self, Box<dyn Error>> {
        if answer.trim_ascii().is_empty() {
            return Err("this file is empty: a node says nothing to a wrong password".into());
        }
        let answer: Value = serde_json::from_slice(answer)
            .map_err(|error| format!("this is not the whole answer of a node: {error}"))?;
        if let Some(reason) = answer["error"]["message"].as_str() {
            return Err(format!("the node answered: {reason}").into());
        }
        // The answer of the node itself, or the whole reply around it.
        let listed = answer.get("result").unwrap_or(&answer);
        if listed.get(0).is_some_and(Value::is_string) {
            return Err("this is a list of names alone. Ask for `getrawmempool true`".into());
        }
        let listed = listed.as_object().ok_or("this is not a list of transactions")?;
        let mut waiting = Self::default();
        for (txid, place) in listed.keys().zip(0..) {
            waiting.txids.push(txid.clone());
            waiting.places.insert(txid.clone(), place);
        }
        for (txid, details) in listed {
            let missing = |what: &str| format!("{txid}: {what}. Ask for `getrawmempool true`");
            let bitcoins = details["fees"]["base"].as_f64().ok_or_else(|| missing("no fee"))?;
            let weight = details["weight"].as_i64().ok_or_else(|| missing("no weight"))?;
            let parents = details["depends"].as_array().ok_or_else(|| missing("no `depends`"))?;
            let mut needs = Vec::new();
            for parent in parents {
                let place = parent.as_str().and_then(|parent| waiting.places.get(parent));
                needs.push(*place.ok_or_else(|| missing("it spends one that does not wait"))?);
            }
            let brings = (bitcoins * SATS_PER_BITCOIN).round() as i64;
            waiting.transactions.push(Thing { brings, takes: weight, needs });
        }
        let fees_sats: i128 = waiting.transactions.iter().map(|each| i128::from(each.brings)).sum();
        if fees_sats > ALL_THE_SATS {
            return Err("the fees of this list add up to more bitcoins than there are".into());
        }
        Ok(waiting)
    }

    pub fn place_of(&self, txid: &str) -> Result<usize, String> {
        let place = self.places.get(&txid.to_lowercase());
        place.copied().ok_or_else(|| format!("{txid}: this transaction does not wait"))
    }
}

/// The transactions that go in the next block, in its order, when it has `room` weight units.
pub fn next_block(transactions: &[Thing], room: i64) -> Result<Vec<usize>, Box<dyn Error>> {
    let mut list: Vec<(FeeAndWeight, &[usize])> = Vec::with_capacity(transactions.len());
    for Thing { brings, takes, needs } in transactions {
        list.push((FeeAndWeight::transaction(*brings, *takes)?, needs));
    }
    match fill_block(&list, room) {
        Ok(block) => Ok(block.transactions),
        // Older nodes let more than 64 transactions hang together.
        Err(FillBlockError::ClusterTooLarge { .. }) => Ok(best_that_fit(transactions, room)?),
        Err(error) => Err(error.into()),
    }
}
