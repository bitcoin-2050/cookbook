//! The block files of a node, whose bytes are masked on the disk, copied as other programs read them.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use bitcoin2050_obfuscation::{ObfuscationKey, read_key_file};
use bitcoin2050_primitives::{BlockHeader, BlockView};

use crate::new_file::{NewFile, named};

/// Before each block: four bytes that name the network, then the size of the block.
const BLOCK_HEADING_BYTES: usize = 8;
const NETWORK_BYTES: usize = 4;
type Network = [u8; NETWORK_BYTES];
const BLOCKS_THAT_NAME_THE_NETWORK: usize = 3;
const HASH_BYTES: usize = 32;
/// The node of the tests may be late, on a busy computer.
const TIME_TO_WRITE_A_BLOCK: Duration = Duration::from_millis(if cfg!(test) { 2_000 } else { 500 });
/// A system dates a file by a clock that goes by steps, of four milliseconds on Linux, of sixteen on Windows: two writes in one step have the
/// same date.
const LONGER_THAN_A_STEP: Duration = Duration::from_millis(20);
const A_MINUTE: Duration = Duration::from_secs(60);
const NOT_OURS: &str =
    "this file has something else than the blocks of this node, and stays: give another folder";

#[derive(Debug, PartialEq, Eq)]
pub struct Copied {
    pub blocks: u64,
    pub bytes: u64,
}

/// A node older than 2024 has no key, and its files are readable as they are.
pub fn key_of(blocks: &Path) -> Result<ObfuscationKey, Box<dyn Error>> {
    Ok(read_key_file(&blocks.join("xor.dat"))?.unwrap_or(ObfuscationKey::NONE))
}

/// `blk00000.dat` and those that follow it. A folder without one is an error: it is another folder.
pub fn block_files(blocks: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(blocks).map_err(|error| named(blocks, &error))? {
        let entry = entry.map_err(|error| named(blocks, &error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("blk") && name.ends_with(".dat") {
            files.push(entry.path());
        }
    }
    if files.is_empty() {
        return Err(named(blocks, &io::Error::other("no blk*.dat file here")));
    }
    files.sort();
    Ok(files)
}

/// Makes the readable copy of one file. It gives nothing when the copy is there, and the node wrote nothing since. What is neither a block nor room
/// for the next ones is left out: the copy has the others, and this is an error, tonight and every night until the file is good again. A file of this
/// name that holds anything else, the blocks of another node for example, is never written over.
pub fn copy_if_new(masked: &Path, copy: &Path, key: ObfuscationKey) -> io::Result<Option<Copied>> {
    let in_file = |error: io::Error| named(masked, &error);
    loop {
        let metadata = fs::metadata(masked).map_err(in_file)?;
        let written_at = metadata.modified()?;
        let has_its_time = fs::metadata(copy)
            .and_then(|copy| copy.modified())
            .is_ok_and(|time| time == written_at);
        if has_its_time && starts_as_its_copy(masked, copy, key).map_err(in_file)? {
            return Ok(None);
        }
        wait_for_another_date(written_at);
        let blocks = blocks_of(fs::read(masked).map_err(in_file)?, key);
        let is_good = blocks.as_ref().is_ok_and(|blocks| blocks.damage.is_empty());
        if !is_good {
            // The node may be in the middle of a block.
            thread::sleep(TIME_TO_WRITE_A_BLOCK);
            if fs::metadata(masked).and_then(|now| now.modified()).map_err(in_file)? != written_at {
                continue;
            }
        }
        let blocks = blocks.map_err(in_file)?;
        if !blocks.have_all_of(&content_of(copy)?) {
            let refusal = named(copy, &io::Error::other(NOT_OURS));
            let damage = in_file(blocks.damaged("The copy has more, and stays as it is"));
            return Err(if is_good { refusal } else { damage });
        }
        let mut new = NewFile::again(copy, &metadata)?;
        let mut output = BufWriter::new(&mut new);
        for block in &blocks.places {
            output.write_all(&blocks.plain[block.clone()])?;
        }
        output.flush()?;
        drop(output);
        new.file().set_modified(if is_good { written_at } else { older_than(written_at) })?;
        new.replace()?;
        if is_good {
            return Ok(Some(blocks.copied()));
        }
        let others = match blocks.places.len() {
            1 => "In the copy: 1 other".to_owned(),
            count => format!("In the copy: {count} others"),
        };
        return Err(in_file(blocks.damaged(&others)));
    }
}

/// Whatever the node writes from now on has another date than this one, and the next night sees it.
fn wait_for_another_date(written_at: SystemTime) {
    // A date to come is not one that this clock gives now.
    if let Ok(age) = written_at.elapsed() {
        thread::sleep(LONGER_THAN_A_STEP.saturating_sub(age));
    }
}

/// The date of a copy that lacks a block. With that of its own making, it would pass for a good one if the node wrote the block again in the
/// same step of the clock.
fn older_than(written_at: SystemTime) -> SystemTime {
    written_at.checked_sub(A_MINUTE).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// The copy of before, or nothing.
fn content_of(copy: &Path) -> io::Result<Vec<u8>> {
    match fs::read(copy) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        content => content.map_err(|error| named(copy, &error)),
    }
}

/// A block file in plain, and where its blocks are, each with its heading.
struct Blocks {
    plain: Vec<u8>,
    places: Vec<Range<usize>>,
    /// What lies between them and is no block.
    damage: Vec<Range<usize>>,
}

/// Whether `copy` starts with the plain bytes of `masked`. The time alone does not tell: `cp -p` gives it to a file that is masked still.
fn starts_as_its_copy(masked: &Path, copy: &Path, key: ObfuscationKey) -> io::Result<bool> {
    let start_of = |path: &Path| {
        let mut start = Vec::new();
        File::open(path)?.take(NETWORK_BYTES as u64).read_to_end(&mut start)?;
        io::Result::Ok(start)
    };
    Ok(key.applied_to_file(start_of(masked)?) == start_of(copy)?)
}

/// Goes from block to block. The last file of a node ends with room for the next blocks, zeros that were never masked: unmasked with the rest, they
/// would become the key, repeated.
fn blocks_of(masked: Vec<u8>, key: ObfuscationKey) -> io::Result<Blocks> {
    let written = masked.iter().rposition(|&byte| byte != 0).map_or(0, |last| last + 1);
    let plain = key.applied_to_file(masked);
    let network = network_of(&plain[..written])?;
    let (mut places, mut damage) = (Vec::new(), Vec::new());
    let mut start = 0;
    while start < written {
        if let Some(block) = block_at(&plain, start, network) {
            start = block.end;
            places.push(block);
            continue;
        }
        let next = (start + 1..written).find(|&next| block_at(&plain, next, network).is_some());
        let end = end_of_block(&plain, start).filter(|_| is_named(&plain, start, network));
        if next.is_none() && plain.len() < end.unwrap_or(plain.len()) {
            return Err(io::Error::new(ErrorKind::UnexpectedEof, "the last block is cut"));
        }
        damage.push(start..next.unwrap_or(written));
        start = next.unwrap_or(written);
    }
    Ok(Blocks { plain, places, damage })
}

/// The four bytes that name the network. They come before each block, and the disk may have damaged those of the first one: what most of the first
/// blocks have is right.
fn network_of(plain: &[u8]) -> io::Result<Network> {
    let mut names: Vec<Network> = Vec::new();
    let mut start = 0;
    while names.len() < BLOCKS_THAT_NAME_THE_NETWORK && start < plain.len() {
        let block = whole_block_behind(plain, start);
        names.extend(block.as_ref().and_then(|_| plain[start..].first_chunk()));
        start = block.map_or(start + 1, |block| block.end);
    }
    let is_of_most =
        |name: &&Network| names.iter().filter(|other| other == name).count() > names.len() / 2;
    match names.iter().find(is_of_most) {
        Some(name) => Ok(*name),
        // No block at all: whatever stands here is told as damage.
        None if names.is_empty() => Ok(plain.first_chunk().copied().unwrap_or_default()),
        None => {
            let reason = "damaged: its first blocks do not name the same network";
            Err(io::Error::new(ErrorKind::InvalidData, reason))
        }
    }
}

fn is_named(plain: &[u8], start: usize, network: Network) -> bool {
    plain.get(start..).is_some_and(|rest| rest.starts_with(&network))
}

/// The block of this network that starts here, with its heading.
fn block_at(plain: &[u8], start: usize, network: Network) -> Option<Range<usize>> {
    is_named(plain, start, network).then(|| whole_block_behind(plain, start)).flatten()
}

/// A block, whatever the four bytes before it: its own make transactions, they are those that its header names, and the header has its work.
fn whole_block_behind(plain: &[u8], start: usize) -> Option<Range<usize>> {
    let place = start..end_of_block(plain, start)?;
    let block = plain.get(place.clone())?.get(BLOCK_HEADING_BYTES..)?;
    let block = BlockView::decode_exact(block).ok()?;
    let is_whole = has_its_work(&block.header)
        && block.compute_merkle_root().root() == block.header.merkle_root;
    is_whole.then_some(place)
}

/// Where a block says that it ends.
fn end_of_block(plain: &[u8], start: usize) -> Option<usize> {
    let size = plain.get(start + NETWORK_BYTES..)?.first_chunk()?;
    Some(start + BLOCK_HEADING_BYTES + usize::try_from(u32::from_le_bytes(*size)).ok()?)
}

/// Whether the hash of a header is not above its target. One bit changed anywhere in it makes another hash: on the real network, none that is low enough.
fn has_its_work(header: &BlockHeader) -> bool {
    // `bits` is a number in three bytes, and how many bytes the target has from there down.
    let [size, number @ ..] = header.bits.to_be_bytes();
    let mut target = [0; HASH_BYTES];
    let place = HASH_BYTES
        .checked_sub(size.into())
        .and_then(|start| target.get_mut(start..start + number.len()));
    let Some(place) = place else { return false };
    place.copy_from_slice(&number);
    let mut hash = *header.block_hash().as_hash().as_bytes();
    hash.reverse(); // the largest byte first, as in the target
    hash <= target
}

impl Blocks {
    fn copied(&self) -> Copied {
        let bytes: usize = self.places.iter().map(Range::len).sum();
        Copied { blocks: self.places.len() as u64, bytes: bytes as u64 }
    }

    /// Whether each block of this copy is here too, in the same order: then nothing is lost when ours takes its place. A node only adds blocks to a file.
    fn have_all_of(&self, copy: &[u8]) -> bool {
        let mut left = copy;
        for place in &self.places {
            left = left.strip_prefix(&self.plain[place.clone()]).unwrap_or(left);
        }
        left.is_empty()
    }

    fn damaged(&self, what_of_the_copy: &str) -> io::Error {
        let places: Vec<String> = self
            .damage
            .iter()
            .map(|damage| format!("{} bytes from byte {}", damage.len(), damage.start))
            .collect();
        let places = places.join(", ");
        let reason = format!("damaged: {places} hold no block. {what_of_the_copy}");
        io::Error::new(ErrorKind::InvalidData, reason)
    }
}
