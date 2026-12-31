//! What was asked for last stays in memory. When there is no room left, what nobody asked for in the longest time leaves first.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

/// What each value takes beside its own bytes, measured with millions of them: its places in the two tables, which grow by doubling, and
/// what the allocator keeps for itself.
const TABLES_BYTES: usize = 500;

pub struct Recent<Key> {
    values: HashMap<Key, Held>,
    /// From the one asked for the longest ago to the last one.
    order: BTreeMap<u64, Key>,
    next_turn: u64,
    used_bytes: usize,
    room_bytes: usize,
}

struct Held {
    turn: u64,
    bytes: Vec<u8>,
    /// All that it takes, its key included.
    cost: usize,
}

impl<Key: Clone + Eq + Hash> Recent<Key> {
    pub fn with_room_for(room_bytes: usize) -> Self {
        Self {
            values: HashMap::new(),
            order: BTreeMap::new(),
            next_turn: 0,
            used_bytes: 0,
            room_bytes,
        }
    }

    /// `key_bytes` is what the key itself takes, in each of the two tables. A value too large for the whole room is not kept: it would push
    /// all the others out.
    pub fn put(&mut self, key: Key, key_bytes: usize, mut bytes: Vec<u8>) {
        self.remove(&key);
        bytes.shrink_to_fit(); // the room taken while compressing would count too
        let cost = bytes.len() + 2 * key_bytes + TABLES_BYTES;
        if cost > self.room_bytes {
            return;
        }
        while self.used_bytes + cost > self.room_bytes {
            let Some((_, oldest)) = self.order.pop_first() else { break };
            self.remove(&oldest);
        }
        let turn = self.take_turn();
        self.used_bytes += cost;
        self.order.insert(turn, key.clone());
        self.values.insert(key, Held { turn, bytes, cost });
    }

    pub fn get<Asked: Eq + Hash + ?Sized>(&mut self, key: &Asked) -> Option<&[u8]>
    where
        Key: Borrow<Asked>,
    {
        let turn = self.take_turn();
        let held = self.values.get_mut(key)?;
        let key = self.order.remove(&held.turn)?;
        self.order.insert(turn, key);
        held.turn = turn;
        Some(&held.bytes)
    }

    pub fn remove<Asked: Eq + Hash + ?Sized>(&mut self, key: &Asked)
    where
        Key: Borrow<Asked>,
    {
        if let Some(held) = self.values.remove(key) {
            self.order.remove(&held.turn);
            self.used_bytes -= held.cost;
        }
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// An estimate of the memory that it takes, tables included.
    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    /// What the values take alone.
    pub fn value_bytes(&self) -> usize {
        self.values.values().map(|held| held.bytes.len()).sum()
    }

    fn take_turn(&mut self) -> u64 {
        self.next_turn += 1;
        self.next_turn
    }
}
