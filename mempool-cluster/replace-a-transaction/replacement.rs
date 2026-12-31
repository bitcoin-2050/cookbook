//! What the new version of a transaction that waits has to pay, for nodes to take it in place of the old one.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeSet;
use std::error::Error;

use bitcoin2050_mempool_cluster::{
    DiagramComparison, FeeAndWeight, FeeRateDiagram, MAX_TRANSACTION_WEIGHT_UNITS,
};

use crate::mempool::WEIGHT_UNITS_PER_VIRTUAL_BYTE;
use crate::order::{Thing, best_order};

/// What the new version pays for its own way through the network, on top of all that it replaces. Recent nodes ask for a
/// tenth of it: this is enough for the older ones too.
const SATS_ON_TOP_PER_VIRTUAL_BYTE: i64 = 1;
/// A tenth of a bitcoin: past this, somebody made a mistake.
const MOST_SATS: i64 = 10_000_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Replacement {
    pub fee_sats: i64,
    /// The old version, and all that spends it: they leave with it.
    pub replaced: usize,
    pub replaced_sats: i64,
}

/// Two rules: the new version pays more than all that it replaces, and miners earn more with it whatever the room that they have. It spends
/// the same coins as the old one, and has the same size unless you give another.
pub fn replacement_of(
    waiting: &[Thing],
    old: usize,
    virtual_bytes: Option<i64>,
) -> Result<Replacement, Box<dyn Error>> {
    let of_the_size = |size: i64| size.saturating_mul(WEIGHT_UNITS_PER_VIRTUAL_BYTE);
    let weight_units = virtual_bytes.map_or(waiting[old].takes, of_the_size);
    if !(1..=MAX_TRANSACTION_WEIGHT_UNITS).contains(&weight_units) {
        return Err("no transaction has this size".into());
    }
    let linked = linked_to(waiting, old);
    let replaced = spenders_of(waiting, old);
    let before = earnings(&among(waiting, &linked))?;
    let mut new = waiting.to_vec();
    new[old].takes = weight_units;
    let left: BTreeSet<usize> =
        linked.iter().copied().filter(|place| *place == old || !replaced.contains(place)).collect();
    let mut is_better = |fee_sats: i64| -> Result<bool, Box<dyn Error>> {
        new[old].brings = fee_sats;
        let after = earnings(&among(&new, &left))?;
        Ok(after.compare(&before) == DiagramComparison::Better)
    };

    let replaced_sats: i64 = replaced.iter().map(|&place| waiting[place].brings).sum();
    let size = (weight_units + WEIGHT_UNITS_PER_VIRTUAL_BYTE - 1) / WEIGHT_UNITS_PER_VIRTUAL_BYTE;
    let least_sats = replaced_sats + size * SATS_ON_TOP_PER_VIRTUAL_BYTE;
    if least_sats > MOST_SATS || !is_better(MOST_SATS)? {
        return Err("no reasonable fee is enough".into());
    }
    let (mut low, mut high) = (least_sats, MOST_SATS);
    while low < high {
        let middle = low + (high - low) / 2;
        if is_better(middle)? {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    Ok(Replacement { fee_sats: high, replaced: replaced.len(), replaced_sats })
}

/// What miners earn from these transactions, for each room that they may have.
fn earnings(transactions: &[Thing]) -> Result<FeeRateDiagram, Box<dyn Error>> {
    let mut steps = Vec::new();
    for group in best_order(transactions)? {
        steps.push(FeeAndWeight::set_total(group.brings, group.takes)?);
    }
    Ok(FeeRateDiagram::from_chunk_fee_rates(&steps)?)
}

/// These transactions alone, in a list of their own.
fn among(waiting: &[Thing], places: &BTreeSet<usize>) -> Vec<Thing> {
    let position_of = |wanted: &usize| places.iter().position(|place| place == wanted);
    let own = |place: &usize| Thing {
        needs: waiting[*place].needs.iter().filter_map(position_of).collect(),
        ..waiting[*place]
    };
    places.iter().map(own).collect()
}

/// `place`, what spends it, and so on.
fn spenders_of(waiting: &[Thing], place: usize) -> BTreeSet<usize> {
    grown_from(waiting, place, |found, child, parents| {
        if parents.iter().any(|parent| found.contains(parent)) {
            found.insert(child);
        }
    })
}

/// `place`, and all that a parent or a child links to it, directly or not.
fn linked_to(waiting: &[Thing], place: usize) -> BTreeSet<usize> {
    grown_from(waiting, place, |found, child, parents| {
        if found.contains(&child) || parents.iter().any(|parent| found.contains(parent)) {
            found.insert(child);
            found.extend(parents);
        }
    })
}

/// Shows every transaction and its parents to `add`, again and again, until nothing more is found.
fn grown_from(
    waiting: &[Thing],
    place: usize,
    add: impl Fn(&mut BTreeSet<usize>, usize, &[usize]),
) -> BTreeSet<usize> {
    let mut found = BTreeSet::from([place]);
    loop {
        let count = found.len();
        for (child, transaction) in waiting.iter().enumerate() {
            add(&mut found, child, &transaction.needs);
        }
        if found.len() == count {
            return found;
        }
    }
}
