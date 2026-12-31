//! Tells whether a snapshot of the coins is true.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use bitcoin2050_snapshot::{SnapshotMetadata, SnapshotReader, verify_snapshot};

use crate::trusted::{NodeAnswer, anchor_for, explained, read_start};

/// Reads the whole file, and gives what it holds once the hash of its coins is the right one. One coin missing, added or changed gives
/// another hash.
pub fn check(
    snapshot: &Path,
    answer: Option<&NodeAnswer>,
) -> Result<SnapshotMetadata, Box<dyn Error>> {
    let mut file = File::open(snapshot)?;
    let start = read_start(&mut file)?;
    // What the file must be comes from elsewhere.
    let metadata = *SnapshotReader::open(start.as_slice())?.metadata();
    let anchor = anchor_for(&metadata, answer)?;
    // A pipe gives its first bytes once: they go in front of the others again.
    let verified = verify_snapshot(start.as_slice().chain(file), &anchor);
    let verified = verified.map_err(|refusal| explained(&refusal))?;
    Ok(*verified.metadata())
}
