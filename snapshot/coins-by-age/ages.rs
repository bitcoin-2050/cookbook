//! How much of what exists has not moved for a day, a year, ten years.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::io::Read;

use bitcoin2050_primitives::constants::MAX_MONEY_SATS;
use bitcoin2050_snapshot::{ReadProgress, SnapshotCoin, SnapshotReader};

use crate::trusted::{NodeAnswer, height_of};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub coin_count: u64,
    pub sats: u64,
}

impl Part {
    fn add(&mut self, other: Self) {
        self.coin_count += other.coin_count;
        self.sats += other.sats;
    }
}

/// The coins of a snapshot, by the block that made them. A coin is made once and spent once: that is when it moved last.
pub struct Ages {
    pub everything: Part,
    /// The block of the snapshot. `None` when only its hash is known.
    pub known_height: Option<u32>,
    of_block: BTreeMap<u32, Part>,
}

impl Ages {
    /// `answer` is what the node said when it wrote the snapshot.
    pub fn read(snapshot: impl Read, answer: Option<&NodeAnswer>) -> Result<Self, Box<dyn Error>> {
        let mut reader = SnapshotReader::open(snapshot)?;
        let known_height = height_of(reader.metadata(), answer)?;
        let mut ages =
            Self { everything: Part::default(), known_height, of_block: BTreeMap::new() };
        let mut entry = SnapshotCoin::empty();
        while reader.read_coin(&mut entry)? == ReadProgress::CoinRead {
            let coin = Part { coin_count: 1, sats: entry.coin.amount_sats };
            ages.everything.add(coin);
            if ages.everything.sats > MAX_MONEY_SATS.cast_unsigned() {
                return Err("these are more bitcoins than can exist: the file is false".into());
            }
            ages.of_block.entry(entry.coin.height).or_default().add(coin);
        }
        let newest = ages.newest_block();
        if let Some(height) = known_height.filter(|height| *height < newest) {
            return Err(
                format!("it has a coin of block {newest}, after its own block {height}").into()
            );
        }
        Ok(ages)
    }

    /// The block of the snapshot. When nobody told it, its newest coin does: what a miner earns cannot be spent before a hundred blocks. A miner
    /// who throws their reward away leaves no coin, though, and then the true height is a block or two above.
    pub fn height(&self) -> u32 {
        self.known_height.unwrap_or(self.newest_block())
    }

    fn newest_block(&self) -> u32 {
        self.of_block.keys().next_back().copied().unwrap_or(0)
    }

    /// The coins that did not move for so many blocks, or more.
    pub fn still_for(&self, age_blocks: u32) -> Part {
        let mut part = Part::default();
        if let Some(last_block) = self.height().checked_sub(age_blocks) {
            self.of_block.range(..=last_block).for_each(|(_, coins)| part.add(*coins));
        }
        part
    }
}
