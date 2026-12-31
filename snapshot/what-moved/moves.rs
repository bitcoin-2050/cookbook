//! What was spent and what was made between two snapshots of one chain, whatever their size.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cmp::Ordering;
use std::error::Error;
use std::io::{Read, Write};

use bitcoin2050_primitives::SerializedAmount;
use bitcoin2050_snapshot::{ReadProgress, SnapshotCoin, SnapshotReader, compare_in_database_order};

/// One of the two files, and the coin where its reading stands.
pub struct Side<Source: Read> {
    name: String,
    reader: SnapshotReader<Source>,
    entry: SnapshotCoin,
    is_over: bool,
    newest_block: u32,
}

impl<Source: Read> Side<Source> {
    /// `name` is for the errors: two files are read together.
    pub fn open(name: &str, source: Source) -> Result<Self, String> {
        let reader = SnapshotReader::open(source).map_err(|error| format!("{name}: {error}"))?;
        let (name, entry) = (name.to_owned(), SnapshotCoin::empty());
        let mut side = Self { name, reader, entry, is_over: false, newest_block: 0 };
        side.advance()?;
        Ok(side)
    }

    fn advance(&mut self) -> Result<(), String> {
        let progress = self.reader.read_coin(&mut self.entry);
        let progress = progress.map_err(|error| format!("{}: {error}", self.name))?;
        self.is_over = progress != ReadProgress::CoinRead;
        if !self.is_over {
            self.newest_block = self.newest_block.max(self.entry.coin.height);
        }
        Ok(())
    }

    fn write(&self, sign: char, output: &mut impl Write) -> Result<(), Box<dyn Error>> {
        let amount = SerializedAmount(self.entry.coin.amount_sats.try_into()?);
        writeln!(output, "{sign} {} {amount}", self.entry.outpoint)?;
        Ok(())
    }
}

/// Writes `-` for a coin that is gone, `+` for a new one. Every snapshot has its coins in the same order, so both files are read side by
/// side, with one coin of each in memory.
pub fn write_moves<Older: Read, Newer: Read>(
    mut older: Side<Older>,
    mut newer: Side<Newer>,
    output: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    if older.reader.metadata().network != newer.reader.metadata().network {
        return Err("these snapshots are of two networks".into());
    }
    let (mut spent, mut made, mut kept) = (0_u64, 0_u64, 0_u64);
    let mut oldest_made = u32::MAX;
    loop {
        // The one that is behind moves on.
        let order = match (older.is_over, newer.is_over) {
            (true, true) => break,
            (false, true) => Ordering::Less,
            (true, false) => Ordering::Greater,
            _ => compare_in_database_order(&older.entry.outpoint, &newer.entry.outpoint),
        };
        match order {
            Ordering::Less => {
                older.write('-', output)?;
                spent += 1;
                older.advance()?;
            }
            Ordering::Greater => {
                newer.write('+', output)?;
                made += 1;
                oldest_made = oldest_made.min(newer.entry.coin.height);
                newer.advance()?;
            }
            Ordering::Equal if older.entry.coin != newer.entry.coin => {
                let coin = older.entry.outpoint;
                return Err(format!("{coin} is not the same in both: two chains").into());
            }
            Ordering::Equal => {
                kept += 1;
                older.advance()?;
                newer.advance()?;
            }
        }
    }
    // The files do not say at which height they were made. Their newest coins do, but for a block whose miner threw the reward away.
    let (first, last) = (older.newest_block, newer.newest_block);
    writeln!(
        output,
        "{spent} spent, {made} made: the newest was of block {first}, and is of block {last}"
    )?;
    output.flush()?;
    if kept == 0 && spent > 0 && made > 0 {
        return Err("no coin is in both: these are two chains".into());
    }
    if first > last {
        return Err(format!("{} has the newest coin: should it come last?", older.name).into());
    }
    // On one chain, a coin of an old block that nobody has spent today was there before too.
    if oldest_made <= first {
        return Err(format!(
            "{} has a coin of block {oldest_made} that {} lacks, and this one goes up to block {first}: these are two branches",
            newer.name, older.name
        )
        .into());
    }
    Ok(())
}
