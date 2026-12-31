//! Tells whether a coin is still there, and what it holds, from the folder that `follow-chain` keeps.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::{OutPoint, SerializedAmount};
use bitcoin2050_utxo_store::{EngineError, PageStore, PageStoreOptions, RecoveryReport};

/// One program at a time has the folder: the next one waits that long for its turn.
const PATIENCE: Duration = Duration::from_secs(5);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(5);

/// The coins of a chain after one of its blocks.
pub struct Coins {
    store: PageStore,
}

impl Coins {
    pub fn open(folder: &Path) -> Result<Self, String> {
        let opened = open_in_turn(|| PageStore::open(folder, PageStoreOptions::default()));
        let store = opened.map_err(|error| match error {
            EngineError::DirectoryLocked { .. } => {
                "another program follows the chain in this folder, or reads it: try again when it has finished"
                    .to_owned()
            }
            EngineError::NoManifest { .. } => "there are no coins in this folder".to_owned(),
            // A full disk, a right that is missing: the files are whole.
            error if !error.is_damage() => error.to_string(),
            EngineError::JournalDamaged { .. } => {
                "a file is damaged. Run follow-chain on this folder: it repairs it".to_owned()
            }
            damage => format!(
                "a file is damaged or missing ({damage}). Remove this folder, and run follow-chain to make it again"
            ),
        })?;
        Ok(Self { store })
    }

    /// The block after which these coins are those of the chain.
    pub fn height(&self) -> u32 {
        self.store.last_commit().tag.height
    }

    /// What the coin holds, and the block that made it. `None` when it was spent, or never made: nobody can tell which from the coins
    /// alone.
    pub fn look(&self, coin: OutPoint) -> Result<Option<(SerializedAmount, u32)>, Box<dyn Error>> {
        let Some(coin) = self.store.coin(&coin.into())? else { return Ok(None) };
        Ok(Some((SerializedAmount(coin.amount_sats.try_into()?), coin.height)))
    }
}

/// Opens the coins as soon as the program that has them lets them go.
fn open_in_turn(
    open: impl Fn() -> Result<(PageStore, RecoveryReport), EngineError>,
) -> Result<PageStore, EngineError> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match open() {
            Err(EngineError::DirectoryLocked { .. }) if Instant::now() < deadline => {
                thread::sleep(TIME_BETWEEN_TRIES);
            }
            opened => return opened.map(|(store, _)| store),
        }
    }
}
