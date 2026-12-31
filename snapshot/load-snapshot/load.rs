//! Puts the coins of a snapshot in a folder where each is found at once, and from where you can follow the chain.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::thread;

use bitcoin2050_snapshot::{
    SnapshotAnchor, SnapshotCoin, SnapshotFile, SnapshotReader, check_store,
};
use bitcoin2050_utxo_store::{
    BlockTag, BulkLoad, EngineError, PageStore, PageStoreOptions, SharedCensus,
};

use crate::given_files::open_file;
use crate::new_file::{Held, hold, named};
use crate::trusted::{NodeAnswer, anchor_for, explained};

/// What each thread keeps in memory while it counts the scripts. The rest goes to the disk.
const SCRIPTS_IN_MEMORY: usize = 1 << 20;

/// What this snapshot must be, from the answer of a node that you trust. Without one, only the few blocks that every node knows will do.
pub fn anchor_of(
    snapshot: &Path,
    answer: Option<&NodeAnswer>,
) -> Result<SnapshotAnchor, Box<dyn Error>> {
    let metadata = *SnapshotReader::open(open_file(snapshot)?)?.metadata();
    Ok(anchor_for(&metadata, answer)?)
}

/// Gives the number of coins. The folder has its name once every coin was read back from it and is true: a load that is cut leaves
/// nothing that looks right, and starts again the next time.
pub fn load(
    snapshot: &Path,
    anchor: &SnapshotAnchor,
    folder: &Path,
) -> Result<usize, Box<dyn Error>> {
    refuse_if_there(folder)?;
    if !fs::metadata(snapshot).map_err(|error| named(snapshot, &error))?.is_file() {
        let words = "give a file, and not a pipe: several threads read it at once";
        return Err(format!("{}: {words}", snapshot.display()).into());
    }
    let counted = with_ending(folder, ".scripts");
    let _alone = alone_in(&counted)?;
    let loaded = load_in(folder, &counted, snapshot, anchor);
    fs::remove_dir_all(&counted).ok(); // whoever waits at our lock removes it in their turn
    loaded
}

fn refuse_if_there(folder: &Path) -> Result<(), String> {
    if folder.exists() {
        return Err(format!("{}: it is there already", folder.display()));
    }
    Ok(())
}

/// One load of a folder at a time. The lock goes away with what the load has counted.
fn alone_in(counted: &Path) -> Result<Held, String> {
    let lock = counted.join("lock");
    loop {
        fs::create_dir_all(counted).map_err(|error| named(counted, &error).to_string())?;
        match hold(&lock) {
            Ok(held) if lock.exists() => return Ok(held),
            Ok(_) => {} // the load before us was just taking it away
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                return Err("another load is at work".to_owned());
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn load_in(
    folder: &Path,
    counted: &Path,
    snapshot: &Path,
    anchor: &SnapshotAnchor,
) -> Result<usize, Box<dyn Error>> {
    refuse_if_there(folder)?; // another load may have ended just before our lock
    let unfinished = with_ending(folder, ".unfinished");
    let threads = thread::available_parallelism()?;
    // Every coin is checked, and on the way the scripts that many coins share are counted: they are written once.
    let census = SharedCensus::spilling_into(counted, SCRIPTS_IN_MEMORY);
    let count_scripts = || {
        let mut counted = census.borrow();
        move |coin: &SnapshotCoin| counted.add(&coin.coin.script_pubkey)
    };
    let file = SnapshotFile::verify(snapshot, anchor, threads, &count_scripts);
    let file =
        file.map_err(|refusal| format!("{}: {}", snapshot.display(), explained(&refusal)))?;
    let mut ranking = census.into_ranking(threads)?;
    ranking.offer_in_parts(&file, threads)?;

    let block_hash = *anchor.base_block_hash().as_hash().as_bytes();
    let base = BlockTag { height: anchor.base_height(), block_hash };
    let options = PageStoreOptions::default();
    let parts = file.in_parts_of(options.segment_target_bytes);
    // An earlier load ended, and the power went off before the folder took its name.
    if PageStore::open(&unfinished, options.clone()).is_ok() {
        fs::remove_dir_all(&unfinished)?;
    }
    let load = BulkLoad::create(&unfinished, ranking.into_table()?, base, options);
    let mut load = load.map_err(|error| match error {
        EngineError::DirectoryLocked { .. } => "another load is at work".to_owned(),
        other => other.to_string(),
    })?;
    load.push_in_parts(&parts, threads)?;
    let (store, _) = load.finish()?;
    // The file may have changed since its check: the coins are read back.
    check_store(&store, anchor, threads)?;
    let count = store.coin_count();
    drop(store); // Windows gives no other name to a folder that is open
    fs::rename(&unfinished, folder).map_err(|error| named(folder, &error))?;
    Ok(count)
}

/// `coins/` is written as `coins`: with its slash, what is beside the folder would be in it.
fn with_ending(folder: &Path, ending: &str) -> PathBuf {
    let mut name = folder.components().as_path().as_os_str().to_owned();
    name.push(ending);
    name.into()
}
