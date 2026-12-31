//! What a child has to pay to bring a transaction that is stuck into the next block.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use crate::mempool::{WEIGHT_UNITS_PER_VIRTUAL_BYTE, next_block};
use crate::order::Thing;

/// A child with one input and one output `bc1q…` weighs this much at most. Each more input takes 272 units.
pub const CHILD_WEIGHT_UNITS: i64 = 438;
/// Nodes pass on what pays 1 satoshi per virtual byte or more.
pub const LEAST_SATS: i64 = CHILD_WEIGHT_UNITS / WEIGHT_UNITS_PER_VIRTUAL_BYTE + 1;
/// Nodes refuse a transaction when more than so many, or more than so many virtual bytes, would hang together with it. An operator may choose
/// other limits: the program of the most common node has these.
pub const MOST_TOGETHER: usize = 64;
pub const MOST_VIRTUAL_BYTES_TOGETHER: i64 = 101_000;
/// A tenth of a bitcoin: past this, somebody made a mistake.
pub const MOST_SATS: i64 = 10_000_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// It is in the next block without any help.
    NoChildNeeded,
    /// The least that brings both in.
    Pay(i64),
    NoReasonableFee,
    /// Nodes refuse any child of it: what hangs together with it, itself included, is at one of their limits.
    GroupIsFull {
        count: usize,
        virtual_bytes: i64,
    },
}

pub fn fee_of_the_child(
    waiting: &[Thing],
    stuck: usize,
    room: i64,
) -> Result<Answer, Box<dyn Error>> {
    if next_block(waiting, room)?.contains(&stuck) {
        return Ok(Answer::NoChildNeeded);
    }
    let group = group_of(waiting, stuck);
    let weight: i64 = group.iter().map(|&place| waiting[place].takes).sum();
    if group.len() >= MOST_TOGETHER
        || weight + CHILD_WEIGHT_UNITS > MOST_VIRTUAL_BYTES_TOGETHER * WEIGHT_UNITS_PER_VIRTUAL_BYTE
    {
        let virtual_bytes = weight / WEIGHT_UNITS_PER_VIRTUAL_BYTE;
        return Ok(Answer::GroupIsFull { count: group.len(), virtual_bytes });
    }
    let mut with_child = waiting.to_vec();
    with_child.push(Thing { brings: 0, takes: CHILD_WEIGHT_UNITS, needs: vec![stuck] });
    let mut gets_in = |fee_sats: i64| -> Result<bool, Box<dyn Error>> {
        with_child[waiting.len()].brings = fee_sats;
        Ok(next_block(&with_child, room)?.contains(&waiting.len()))
    };
    if !gets_in(MOST_SATS)? {
        return Ok(Answer::NoReasonableFee);
    }
    // Halves: `too_little` never brings it in, `enough` always does.
    let (mut too_little, mut enough) = (LEAST_SATS - 1, MOST_SATS);
    while enough - too_little > 1 {
        let middle = too_little + (enough - too_little) / 2;
        if gets_in(middle)? {
            enough = middle;
        } else {
            too_little = middle;
        }
    }
    Ok(Answer::Pay(enough))
}

/// The places of all that hangs together with this one: what it spends, what spends it, and so on from each of them.
fn group_of(waiting: &[Thing], place: usize) -> Vec<usize> {
    let mut spent_by = vec![Vec::new(); waiting.len()];
    for (child, transaction) in waiting.iter().enumerate() {
        for &parent in &transaction.needs {
            spent_by[parent].push(child);
        }
    }
    let mut group = vec![place];
    let mut is_in_it = vec![false; waiting.len()];
    is_in_it[place] = true;
    let mut looked_at = 0;
    while let Some(&next) = group.get(looked_at) {
        for &other in waiting[next].needs.iter().chain(&spent_by[next]) {
            if !std::mem::replace(&mut is_in_it[other], true) {
                group.push(other);
            }
        }
        looked_at += 1;
    }
    group
}
