//! The computer that wants the blocks: it asks for those that it lacks, and believes nothing but the hashes.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_block_codec::{MAX_RECORD_SIZE_BYTES, read_stored_block};
use bitcoin2050_primitives::{BlockHash, Hash256};
use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::new_file::{NewFile, hold, named, remove_abandoned};
use crate::served::{hear_in_pieces, want};
use crate::whole_block::hash_of_whole;

use crate::held_file;

/// More blocks than there will be in twenty years.
const MOST_BLOCKS: usize = 2_000_000;
const HASH_BYTES: usize = 32;
/// Blocks asked for before the first of them has come: on a far line, asking one by one would mostly be waiting.
const ASKED_AT_ONCE: usize = 16;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Copied {
    pub already_here: usize,
    pub came: usize,
    pub block_bytes: usize,
    pub sent_bytes: usize,
    /// Those that did not come, or were not what their hash says, each with its reason.
    pub refused: Vec<String>,
}

/// Writes a file `<hash>.raw` for each block that the folder does not have. Started again after a cut, it asks for fewer.
pub fn copy_missing(mut peer: KnownPeer, folder: &Path) -> Result<Copied, Box<dyn Error>> {
    fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
    let _alone = hold(&folder.join(".lock"))?; // two copies would ask for the same blocks
    remove_abandoned(folder)?;
    let mut list = Vec::new();
    hear_in_pieces(&mut peer, "hashes", MOST_BLOCKS * HASH_BYTES, &mut list)?;
    let hashes = list.as_chunks::<HASH_BYTES>().0.iter();
    let hashes = hashes.map(|hash| BlockHash::from_hash(Hash256::from_bytes(*hash)));
    let (here, missing): (Vec<_>, Vec<_>) = hashes.partition(|hash| path_of(folder, hash).exists());

    let mut copied = Copied { already_here: here.len(), ..Copied::default() };
    for wanted in missing.iter().take(ASKED_AT_ONCE) {
        peer.say("want", &want(wanted, begun(folder, wanted)?.len()))?;
    }
    for (place, wanted) in missing.iter().enumerate() {
        let mut record = begun(folder, wanted)?;
        let came_before = record.len();
        let heard = hear_in_pieces(&mut peer, "block", MAX_RECORD_SIZE_BYTES, &mut record);
        if let Err(error) = heard {
            // The line fell: the next call goes on from here. Of a server that says anything else, nothing is kept.
            if error.is_a_cut() || matches!(error, CallError::Silence | CallError::HungUp) {
                keep_what_came(folder, wanted, &record)?;
            }
            return Err(error.into());
        }
        if let Some(next) = missing.get(place + ASKED_AT_ONCE) {
            peer.say("want", &want(next, begun(folder, next)?.len()))?;
        }
        match checked_block(&record, wanted) {
            Ok(block) => {
                let mut file = NewFile::create(&path_of(folder, wanted))?;
                file.write_all(&block)?;
                file.keep()?;
                copied.came += 1;
                copied.block_bytes += block.len();
                copied.sent_bytes += record.len() - came_before;
            }
            // One bad block does not keep the others from coming.
            Err(error) => copied.refused.push(format!("{wanted}: {error}")),
        }
        // Good or bad, its beginning is of no more use.
        if came_before > 0 {
            fs::remove_file(part_of(folder, wanted))?;
        }
    }
    peer.hang_up()?;
    Ok(copied)
}

fn path_of(folder: &Path, hash: &BlockHash) -> PathBuf {
    folder.join(format!("{hash}.raw"))
}

/// Where the beginning of a block waits for the rest, after a line that fell in the middle of it. A line that never lasts for a whole block
/// brings it all the same.
fn part_of(folder: &Path, hash: &BlockHash) -> PathBuf {
    folder.join(format!("{hash}.part"))
}

/// Nothing, most of the time.
fn begun(folder: &Path, hash: &BlockHash) -> io::Result<Vec<u8>> {
    let part = part_of(folder, hash);
    match fs::read(&part) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        read => read.map_err(|error| named(&part, &error)),
    }
}

pub fn keep_what_came(folder: &Path, hash: &BlockHash, record: &[u8]) -> io::Result<()> {
    let part = part_of(folder, hash);
    if record.is_empty() {
        return Ok(());
    }
    // The beginning that was there is in this one. A link that somebody put there goes away too, and is never followed.
    fs::remove_file(&part).ok();
    let written = File::create_new(&part).and_then(|mut file| file.write_all(record));
    written.map_err(|error| named(&part, &error))
}

/// Reads every block of the folder again. One that the disk has damaged takes the name `<hash>.damaged`, and the next `fetch` asks for it.
/// Gives how many are good, and the names of the others.
pub fn put_the_damaged_aside(folder: &Path) -> Result<(usize, Vec<String>), Box<dyn Error>> {
    let (mut good, mut damaged) = (0, Vec::new());
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let path = entry.map_err(|error| named(folder, &error))?.path();
        let hash = path.file_name().and_then(|name| name.to_str()?.strip_suffix(".raw"));
        let Some(hash) = hash.and_then(|hash| hash.parse::<BlockHash>().ok()) else { continue };
        let block = fs::read(&path).map_err(|error| named(&path, &error))?;
        if hash_of_whole(&block).is_ok_and(|found| found == hash) {
            good += 1;
            continue;
        }
        held_file::rename(&path, folder.join(format!("{hash}.damaged")))?;
        damaged.push(hash.to_string());
    }
    Ok((good, damaged))
}

/// The block must be the one that its hash names, to the last signature.
pub fn checked_block(record: &[u8], wanted: &BlockHash) -> Result<Vec<u8>, Box<dyn Error>> {
    if record.is_empty() {
        return Err("the other side cannot read this block".into());
    }
    let block = read_stored_block(record)?;
    if hash_of_whole(&block)? != *wanted {
        return Err("another block came in its place".into());
    }
    Ok(block)
}
