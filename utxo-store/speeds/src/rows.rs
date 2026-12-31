//! The rows, the same for every store. They come in the order of their keys, as the crate and the tables of RocksDB want them.

use std::ops::Range;

pub const KEY_BYTES: usize = 32;
pub const TEXT_BYTES: usize = 24;
/// Each makes a file of a usual size, for both stores.
const ROWS_IN_A_PART: u64 = 500_000;
pub const ROWS_IN_A_ROUND: u64 = 6_000;
/// From one row of a round to the next, as a part of the table: the golden ratio, which leaves no two rows of a round close to one another.
const STEP_IN_PARTS_OF_1000: u64 = 618;

#[derive(Debug, Clone, Copy)]
pub struct Rows {
    pub count: u64,
}

/// A meter, for example: its name, its count, and what else is known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub key: [u8; KEY_BYTES],
    pub number: u64,
    pub text: [u8; TEXT_BYTES],
}

/// Some rows, each with its new number.
pub struct Round {
    pub rows: Vec<Row>,
}

impl Rows {
    /// Those of each part, one after the other.
    pub fn parts(self) -> Vec<Range<u64>> {
        let starts = (0..self.count.div_ceil(ROWS_IN_A_PART)).map(|part| part * ROWS_IN_A_PART);
        starts.map(|start| start..self.count.min(start + ROWS_IN_A_PART)).collect()
    }

    /// The key looks like a hash, and those of all the rows are in their order.
    pub fn row(self, place: u64) -> Row {
        let distance = u64::MAX / self.count;
        let start = place * distance + mixed(place) % distance;
        let mut key = [0; KEY_BYTES];
        let mut words = std::iter::once(start).chain((1..).map(|word| mixed(place ^ (word << 48))));
        for piece in key.as_chunks_mut::<8>().0 {
            *piece = words.next().unwrap_or_default().to_be_bytes();
        }
        let mut text = [0; TEXT_BYTES];
        text[..8].copy_from_slice(&place.to_le_bytes());
        text[8..16].copy_from_slice(&(place % 40_000).to_le_bytes());
        Row { key, number: mixed(place) % 50_000_000, text }
    }

    /// It shares no factor with the number of rows, so that every row has its turn before one comes twice.
    fn step(self) -> u64 {
        let first = self.count * STEP_IN_PARTS_OF_1000 / 1_000;
        (first.max(1)..=self.count).find(|step| shared_factor(*step, self.count) == 1).unwrap_or(1)
    }

    /// The rows of this round, far from one another, as the meters of a town that speak in the same minute.
    pub fn round(self, number: u64) -> Round {
        let first = number * ROWS_IN_A_ROUND;
        let places = (first..first + ROWS_IN_A_ROUND.min(self.count))
            .map(|turn| turn.wrapping_mul(self.step()) % self.count);
        let changed = places.map(|place| {
            let row = self.row(place);
            Row { number: row.number + number + 1, ..row }
        });
        Round { rows: changed.collect() }
    }
}

fn shared_factor(mut one: u64, mut other: u64) -> u64 {
    while other != 0 {
        (one, other) = (other, one % other);
    }
    one
}

/// SplitMix64: numbers that follow one another give others that look drawn.
fn mixed(number: u64) -> u64 {
    let mut mixed = number.wrapping_add(0x9e37_79b9_7f4a_7c15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}
