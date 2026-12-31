//! The crate: a load in parts, then the steps of `things.rs`, the file that the programs of the book share.

use std::num::NonZeroUsize;
use std::path::Path;
use std::thread::available_parallelism;

use bitcoin2050_utxo_store::{
    BlockTag, BulkLoad, Coin, EngineError, OutPoint, PageStoreOptions, ScriptTable, SetInParts,
};

use crate::rows::{Round, Row, Rows};
use crate::things::{Key, Thing, Things, name_in_32_bytes};
use crate::{Outcome, Store};

/// `things.rs` puts it before each text.
const MARK: u8 = 0;
const KEPT: &str = "the rows of the table";

/// The rows as the crate wants them.
struct Set {
    rows: Rows,
    parts: Vec<std::ops::Range<u64>>,
}

impl SetInParts for Set {
    type Failure = EngineError;

    fn part_count(&self) -> usize {
        self.parts.len()
    }

    fn read_part(
        &self,
        position: usize,
        visit: &mut dyn FnMut(&OutPoint, &Coin) -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        for place in self.parts[position].clone() {
            let Row { key, number, text } = self.rows.row(place);
            let script_pubkey = [&[MARK], text.as_slice()].concat().into();
            let coin = Coin { height: 0, is_coinbase: false, amount_sats: number, script_pubkey };
            visit(&key_of(key), &coin)?;
        }
        Ok(())
    }
}

fn key_of(name: [u8; 32]) -> Key {
    Key { txid: name, output_index: 0 }
}

/// Neither this one nor RocksDB reads again what it has just written.
pub fn load(folder: &Path, rows: Rows) -> Outcome<()> {
    let start = BlockTag { height: 0, block_hash: name_in_32_bytes(KEPT) };
    let mut new = BulkLoad::create(folder, ScriptTable::new(), start, PageStoreOptions::default())?;
    let threads = available_parallelism().unwrap_or(NonZeroUsize::MIN);
    new.push_in_parts(&Set { rows, parts: rows.parts() }, threads)?;
    new.finish_adopting_written()?;
    Ok(())
}

pub struct Ours(Things);

impl Store for Ours {
    fn open(folder: &Path) -> Outcome<Self> {
        Ok(Self(Things::open(folder, KEPT)?))
    }

    fn renew(&mut self, round: &Round) -> Outcome<()> {
        let taken: Vec<Key> = round.rows.iter().map(|row| key_of(row.key)).collect();
        let changed = round
            .rows
            .iter()
            .map(|row| (key_of(row.key), Thing { number: row.number, text: row.text.to_vec() }));
        self.0.change(&taken, changed.collect())?;
        Ok(())
    }

    fn sum(&self) -> Outcome<(u64, u64)> {
        let (mut count, mut sum) = (0, 0);
        self.0.now()?.each(|_, thing| {
            count += 1;
            sum += thing.number;
        })?;
        Ok((count, sum))
    }
}
