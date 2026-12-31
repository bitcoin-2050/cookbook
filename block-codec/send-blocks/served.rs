//! The computer that has the blocks: it gives their hashes, then those that it is asked for, a third smaller.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use bitcoin2050_block_codec::{BlockCompression, BlockLayout, CompressionLevel, store_block};
use bitcoin2050_primitives::{BlockHash, Hash256, hex};
use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::new_file::named;

/// Both ends give it, so that a call to this program is worth nothing in another one.
pub const PURPOSE: &str = "send-blocks v3";
/// What goes in one message of the call: when the line falls, no more than this has to come again.
pub const PIECE_BYTES: usize = 128 * 1024;
const HASH_BYTES: usize = 32;
const HEADER_DIGITS: usize = 160;
/// No block has more than four million bytes, of two digits each.
const LONGEST_LINE_BYTES: u64 = 8_000_002;

/// Where each block stands in the file: the blocks themselves stay on the disk.
pub struct Blocks {
    path: PathBuf,
    known: Mutex<Known>,
}

/// What was read of the file so far.
#[derive(Default)]
struct Known {
    /// In the order of the file.
    hashes: Vec<BlockHash>,
    offsets: HashMap<BlockHash, u64>,
    /// Where the next line starts, and how many are before it.
    end: u64,
    lines: usize,
}

impl Blocks {
    pub fn open(path: &Path) -> Result<Self, Box<dyn Error>> {
        let blocks = Self { path: path.to_owned(), known: Mutex::default() };
        blocks.read_what_was_added(LastLine::Whole)?;
        Ok(blocks)
    }

    pub fn count(&self) -> usize {
        self.known().hashes.len()
    }

    /// A list grows while it is served: its new lines count from the next call on.
    fn read_what_was_added(&self, last_line: LastLine) -> Result<(), Box<dyn Error>> {
        let path = &self.path;
        let mut known = self.known();
        let mut file = File::open(path).map_err(|error| named(path, &error))?;
        file.seek(SeekFrom::Start(known.end))?;
        let mut lines = BufReader::new(file);
        loop {
            let mut line = Vec::new();
            let read = lines.by_ref().take(LONGEST_LINE_BYTES).read_until(b'\n', &mut line)?;
            if read == 0 || (last_line == LastLine::BeingWritten && !line.ends_with(b"\n")) {
                return Ok(());
            }
            let offset = known.end;
            known.end += read as u64;
            if line.iter().all(u8::is_ascii_whitespace) {
                continue; // the end of a last line that had none yet
            }
            let header = line.get(..HEADER_DIGITS).and_then(|digits| str::from_utf8(digits).ok());
            let header = header.and_then(|digits| hex::decode(digits).ok());
            known.lines += 1;
            let header = header.ok_or_else(|| {
                format!("{}, line {}: no block here", path.display(), known.lines)
            })?;
            let hash = BlockHash::from_hash(Hash256::double_sha256(&header));
            known.hashes.push(hash);
            known.offsets.insert(hash, offset);
        }
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn record(&self, wanted: &BlockHash) -> Result<Vec<u8>, Box<dyn Error>> {
        let offset = self.known().offsets.get(wanted).copied();
        let offset = offset.ok_or_else(|| format!("{wanted}: no such block"))?;
        let mut file = BufReader::new(File::open(&self.path)?);
        file.seek(SeekFrom::Start(offset))?;
        let mut line = String::new();
        file.take(LONGEST_LINE_BYTES).read_line(&mut line)?;
        let block = hex::decode(line.trim_end())?;
        let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
        Ok(store_block(&block, BlockLayout::PackedWhenSmaller, compression)?.record)
    }

    /// First every hash. Then the other side says those that it wants, until it hangs up. Gives how many it took.
    pub fn give_to(&self, mut peer: KnownPeer) -> Result<usize, CallError> {
        if let Err(error) = self.read_what_was_added(LastLine::BeingWritten) {
            writeln!(io::stderr(), "{error}: only the blocks before it are given").ok(); // a wrong new line stops nobody
        }
        let hashes = self.known().hashes.clone();
        let list: Vec<u8> = hashes.iter().flat_map(|hash| *hash.as_hash().as_bytes()).collect();
        say_in_pieces(&mut peer, "hashes", &list)?;
        let mut count = 0;
        loop {
            let wanted = match peer.hear("want") {
                Ok(wanted) => wanted,
                Err(CallError::HungUp) => return Ok(count),
                Err(error) => return Err(error),
            };
            let (hash, has_already) = read_want(&wanted).ok_or(CallError::NotOurs)?;
            // A block that this disk no longer gives does not stop the others: the other side hears nothing in its place.
            let record = self.record(&hash).unwrap_or_default();
            say_in_pieces(&mut peer, "block", record.get(has_already..).unwrap_or_default())?;
            count += 1;
        }
    }
}

/// What the end of the list is worth, when it has no line end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LastLine {
    /// When the program starts: many programs write none.
    Whole,
    /// While it is served: somebody may be writing it, and the next call will see it.
    BeingWritten,
}

/// Which block, and how many bytes of it came before the line fell.
pub fn want(hash: &BlockHash, has_already: usize) -> Vec<u8> {
    [&hash.as_hash().as_bytes()[..], &(has_already as u64).to_be_bytes()].concat()
}

fn read_want(want: &[u8]) -> Option<(BlockHash, usize)> {
    let (hash, has_already) = want.split_first_chunk::<HASH_BYTES>()?;
    let has_already = u64::from_be_bytes(has_already.try_into().ok()?);
    let hash = BlockHash::from_hash(Hash256::from_bytes(*hash));
    Some((hash, usize::try_from(has_already).ok()?))
}

/// The last piece is the one that is not full: it may be empty.
pub fn say_in_pieces(peer: &mut KnownPeer, word: &str, bytes: &[u8]) -> Result<(), CallError> {
    for piece in bytes.chunks(PIECE_BYTES) {
        peer.say(word, piece)?;
    }
    if bytes.len().is_multiple_of(PIECE_BYTES) {
        peer.say(word, b"")?;
    }
    Ok(())
}

/// Puts the pieces behind those that are there: after an error, `bytes` has what came. The size is limited before memory is taken for it,
/// whoever is at the other end.
pub fn hear_in_pieces(
    peer: &mut KnownPeer,
    word: &str,
    most_bytes: usize,
    bytes: &mut Vec<u8>,
) -> Result<(), CallError> {
    loop {
        let piece = peer.hear(word)?;
        if bytes.len() + piece.len() > most_bytes {
            return Err(CallError::TooLong { bytes: bytes.len() + piece.len() });
        }
        bytes.extend_from_slice(&piece);
        if piece.len() < PIECE_BYTES {
            return Ok(());
        }
    }
}
