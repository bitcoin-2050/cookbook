//! Any number of blocks in one file, a third smaller, each found by its hash.
//!
//! Before each block stands a heading: a mark, the hash, the length, and a checksum of these. When the disk damages one, the archive
//! goes on from the next mark, and loses no other block. A repair turns what was damaged into a hole, that has a heading too. After the
//! last block, one more heading says how many there are: without it, nobody would see that the file was cut between two blocks.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use bitcoin2050_block_codec::{
    BlockCompression, BlockLayout, CompressionLevel, MAX_RECORD_SIZE_BYTES, read_stored_block,
    store_block,
};
use bitcoin2050_primitives::{BlockHash, Hash256};

use crate::command::tell;
use crate::new_file::{Held, NewFile, named, own_file, wait_for, with_ending};
use crate::whole_block::hash_of_whole;

/// The first bytes of the file. Another file given by mistake is left as it is.
const ARCHIVE_MARK: &[u8; 8] = b"blocks 3";
const BLOCK_MARK: &[u8; 4] = b"\xb1ok:";
const HOLE_MARK: &[u8; 4] = b"\xb1no:";
const END_MARK: &[u8; 4] = b"\xb1up:";
/// The mark, the hash, the length, the checksum.
pub const HEADING_BYTES: usize = 4 + 32 + 4 + 4;
/// How much of a damaged file is read at once to find the next heading.
const SEARCHED_BYTES: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub offset: u64,
    pub length: usize,
}

enum Heading {
    Block {
        hash: BlockHash,
        length: usize,
    },
    /// Nothing is left to find in so many bytes.
    Hole {
        length: u64,
    },
    /// Nothing follows. The next blocks are written over it.
    End {
        block_count: u64,
    },
}

pub struct Archive {
    path: PathBuf,
    file: File,
    pub places: HashMap<BlockHash, Place>,
    /// Bytes that are no heading, where one must be: the disk has damaged a block here, or several.
    pub damaged: Vec<Range<u64>>,
    /// Where the last whole block ends.
    end: u64,
    /// How many blocks there were when the archive was saved, 0 if some places were damaged already. `None` when the end is missing: a
    /// program was stopped while it added blocks, or the file was cut.
    pub saved_count: Option<u64>,
    /// Our turn to add. The others may read meanwhile.
    _turn: Option<Held>,
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self, Box<dyn Error>> {
        let file = File::open(path).map_err(|error| named(path, &error))?;
        Self::read(path, file, None)
    }

    /// One program adds at a time: another one waits here.
    pub fn open_to_add(path: &Path) -> Result<Self, Box<dyn Error>> {
        let turn = wait_for(&with_ending(path, ".lock"))?;
        // To write rather than to append: Windows would not let us cut what is damaged at the end.
        let mut options = OpenOptions::new();
        // Never through a link, that somebody put there: `create` would make a file where it leads.
        let is_there = own_file(path)?.is_some();
        let file = options.read(true).write(true).create_new(!is_there).open(path);
        let mut file = file.map_err(|error| named(path, &error))?;
        let mut start = Vec::new();
        let read = (&file).take(ARCHIVE_MARK.len() as u64).read_to_end(&mut start);
        read.map_err(|error| named(path, &error))?;
        let is_new = start.is_empty();
        if start.len() < ARCHIVE_MARK.len() && ARCHIVE_MARK.starts_with(&start) {
            file.rewind()?; // new, or cut in its very first bytes
            file.write_all(ARCHIVE_MARK)?;
        }
        file.rewind()?;
        let mut archive = Self::read(path, file, Some(turn))?;
        let count = archive.places.len() as u64;
        match archive.saved_count {
            None if !is_new => archive.put_aside_what_was_cut()?,
            Some(before) if count < before && archive.damaged.is_empty() => {
                tell(format!("blocks in this archive: {count}, and it had {before}"));
            }
            _ => {}
        }
        Ok(archive)
    }

    /// Goes from heading to heading, without reading the blocks.
    fn read(path: &Path, file: File, turn: Option<Held>) -> Result<Self, Box<dyn Error>> {
        let size = file.metadata()?.len();
        let mut mark = Vec::new();
        let read = (&file).take(ARCHIVE_MARK.len() as u64).read_to_end(&mut mark);
        read.map_err(|error| named(path, &error))?; // a folder opens, and is not read
        let (path, places, damaged) = (path.to_owned(), HashMap::new(), Vec::new());
        let first = ARCHIVE_MARK.len() as u64;
        let mut archive =
            Self { path, file, places, damaged, end: first, saved_count: None, _turn: turn };
        if mark != ARCHIVE_MARK {
            // Another file, unless a block of ours stands near: the disk has then damaged the first bytes.
            let near = size.min(first + (HEADING_BYTES + MAX_RECORD_SIZE_BYTES) as u64);
            if archive.next_heading_after(0, near)?.is_none() {
                let path = archive.path.display();
                return Err(format!("{path}: this is not an archive of blocks").into());
            }
            archive.damaged.push(0..first);
        }

        let mut before = None; // the block that ends where we are
        while archive.end < size {
            let start = archive.end;
            let offset = start + HEADING_BYTES as u64;
            let next = match archive.heading_at(start)? {
                Some(Heading::End { block_count }) if offset == size => {
                    archive.saved_count = Some(block_count);
                    break;
                }
                // The power went off while blocks were written over it.
                Some(Heading::End { .. }) => archive.pass_what_is_damaged(None, size)?,
                Some(Heading::Block { hash, length }) => {
                    let next = offset + length as u64;
                    if next <= size {
                        // A block that was repaired is there twice: the last one is good.
                        archive.places.insert(hash, Place { offset, length });
                        before = Some((start, hash));
                    }
                    next
                }
                Some(Heading::Hole { length }) => offset.saturating_add(length),
                None => archive.pass_what_is_damaged(before.take(), size)?,
            };
            if next > size {
                break; // the power went off while this block was added
            }
            archive.end = next;
        }
        Ok(archive)
    }

    /// There is no heading where one must be. Gives where the next one is, and a place after the file when this is only a piece of one.
    fn pass_what_is_damaged(
        &mut self,
        before: Option<(u64, BlockHash)>,
        size: u64,
    ) -> io::Result<u64> {
        // When bytes are missing in the block before, the next heading stands inside of what it takes for its own.
        let from = before.map_or(self.end, |(start, _)| start);
        let next = match self.next_heading_after(from, size)? {
            Some(next) => next,
            None if size - self.end < HEADING_BYTES as u64 => return Ok(size + 1),
            None => size,
        };
        let mut start = self.end;
        let is_near = next < self.end + HEADING_BYTES as u64;
        if let Some((start_before, hash)) = before.filter(|_| is_near) {
            self.places.remove(&hash); // it has too few bytes, or too many
            start = start_before;
        }
        self.damaged.push(start..next);
        Ok(next)
    }

    fn heading_at(&mut self, start: u64) -> io::Result<Option<Heading>> {
        let mut heading = Vec::new();
        self.file.seek(SeekFrom::Start(start))?;
        (&self.file).take(HEADING_BYTES as u64).read_to_end(&mut heading)?;
        Ok(heading.as_slice().try_into().ok().and_then(read_heading))
    }

    fn next_heading_after(&mut self, start: u64, size: u64) -> io::Result<Option<u64>> {
        let mut from = start + 1;
        while from + HEADING_BYTES as u64 <= size {
            self.file.seek(SeekFrom::Start(from))?;
            let mut bytes = Vec::new();
            (&self.file).take(SEARCHED_BYTES as u64).read_to_end(&mut bytes)?;
            let found = bytes.windows(HEADING_BYTES).position(|bytes| {
                bytes[0] == BLOCK_MARK[0] && bytes.try_into().is_ok_and(is_heading)
            });
            if let Some(place) = found {
                return Ok(Some(from + place as u64));
            }
            // A heading may be cut by the end of this piece.
            from += (bytes.len() + 1 - HEADING_BYTES) as u64;
        }
        Ok(None)
    }

    /// Half a block at the end would hide those added after it. It goes to another file, `<archive>.cut`, rather than nowhere.
    fn put_aside_what_was_cut(&mut self) -> io::Result<()> {
        if self.file.metadata()?.len() == self.end {
            let count = self.places.len();
            tell(format!(
                "the end of this archive was missing. Blocks in it: {count}. Is it as many as you had?"
            ));
            return Ok(());
        }
        let mut aside = with_ending(&self.path, ".cut");
        for number in 2.. {
            if !aside.try_exists()? {
                break;
            }
            aside = with_ending(&self.path, &format!(".cut.{number}"));
        }
        let mut cut = NewFile::create(&aside)?;
        self.file.seek(SeekFrom::Start(self.end))?;
        io::copy(&mut self.file, &mut cut)?;
        cut.keep()?;
        tell(format!("the last block was cut: it is now in {}", aside.display()));
        self.file.set_len(self.end)
    }

    /// A block is checked before it goes in, to the last signature. One that is there already is left out.
    pub fn add(&mut self, block: &[u8]) -> Result<(), Box<dyn Error>> {
        let hash = hash_of_whole(block)?;
        if self.places.contains_key(&hash) {
            return Ok(());
        }
        self.write(hash, block)
    }

    /// Adds this block again if the one that is there was damaged. Gives whether it was.
    pub fn repair(&mut self, block: &[u8]) -> Result<bool, Box<dyn Error>> {
        let hash = hash_of_whole(block)?;
        if self.take(&hash).is_ok() {
            return Ok(false);
        }
        self.write(hash, block)?;
        Ok(true)
    }

    /// Only the heading was damaged? The block behind it is whole, and is added again. Gives how many there were.
    pub fn add_what_can_be_saved(&mut self) -> Result<usize, Box<dyn Error>> {
        let mut saved = 0;
        for place in self.damaged.clone() {
            let Some(length) = (place.end - place.start).checked_sub(HEADING_BYTES as u64) else {
                continue;
            };
            let length = match self.heading_at(place.start)? {
                Some(Heading::Block { length, .. }) => length,
                _ => usize::try_from(length)?.min(MAX_RECORD_SIZE_BYTES),
            };
            let mut record = Vec::new();
            self.file.seek(SeekFrom::Start(place.start + HEADING_BYTES as u64))?;
            (&self.file).take(length as u64).read_to_end(&mut record)?;
            if let Ok(block) = read_stored_block(&record) {
                saved += usize::from(self.repair(&block)?);
            }
        }
        Ok(saved)
    }

    /// Nothing more will be found in the damaged places: from now on they are passed over in silence. Gives how many there were. Call it
    /// after `save`, once the blocks that stood there are in the archive again. It saves once more.
    pub fn close_the_holes(&mut self) -> io::Result<usize> {
        let damaged = std::mem::take(&mut self.damaged);
        for place in &damaged {
            let heading = match (place.end - place.start).checked_sub(HEADING_BYTES as u64) {
                _ if place.start == 0 => ARCHIVE_MARK.to_vec(),
                Some(length) => heading_without_a_block(*HOLE_MARK, length),
                None => continue, // a few bytes that came from nowhere, before the first block
            };
            self.file.seek(SeekFrom::Start(place.start))?;
            self.file.write_all(&heading)?;
        }
        self.save()?;
        Ok(damaged.len())
    }

    fn write(&mut self, hash: BlockHash, block: &[u8]) -> Result<(), Box<dyn Error>> {
        let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
        let record = store_block(block, BlockLayout::PackedWhenSmaller, compression)?.record;
        let heading = heading_of(&hash, u32::try_from(record.len())?);
        self.file.seek(SeekFrom::Start(self.end))?;
        self.file.write_all(&[heading.as_slice(), &record].concat())?;

        let place = Place { offset: self.end + HEADING_BYTES as u64, length: record.len() };
        self.end = place.offset + record.len() as u64;
        self.places.insert(hash, place);
        Ok(())
    }

    /// Writes the end, and comes back once everything that was added is on the disk. Gives the size of the archive.
    pub fn save(&mut self) -> io::Result<u64> {
        // When places are damaged, these blocks are not all those that you had.
        let count = if self.damaged.is_empty() { self.places.len() as u64 } else { 0 };
        // Nothing stays behind the end: half a block that a full disk left there would pass for damage.
        self.file.set_len(self.end)?;
        self.file.seek(SeekFrom::Start(self.end))?;
        self.file.write_all(&heading_without_a_block(*END_MARK, count))?;
        self.file.sync_all()?;
        Ok(self.end + HEADING_BYTES as u64)
    }

    /// The block, byte for byte as it was given, checked again.
    pub fn take(&mut self, wanted: &BlockHash) -> Result<Vec<u8>, Box<dyn Error>> {
        let place = self.places.get(wanted).ok_or_else(|| format!("{wanted}: no such block"))?;
        self.file.seek(SeekFrom::Start(place.offset))?;
        let mut record = vec![0; place.length];
        self.file.read_exact(&mut record)?;
        // Which of its checksums says so would help nobody: another copy will.
        let block = read_stored_block(&record).ok();
        let good = block.filter(|block| hash_of_whole(block).is_ok_and(|hash| hash == *wanted));
        Ok(good.ok_or_else(|| format!("{wanted}: damaged by the disk"))?)
    }

    /// From the first one added to the last.
    pub fn in_order(&self) -> Vec<(BlockHash, Place)> {
        let mut places: Vec<_> = self.places.iter().map(|(hash, place)| (*hash, *place)).collect();
        places.sort_by_key(|(_, place)| place.offset);
        places
    }
}

fn heading_of(hash: &BlockHash, length: u32) -> Vec<u8> {
    with_checksum(&[&BLOCK_MARK[..], hash.as_hash().as_bytes(), &length.to_le_bytes()].concat())
}

/// A hole, or the end, with its number.
fn heading_without_a_block(mark: [u8; 4], number: u64) -> Vec<u8> {
    let nothing = [0; HEADING_BYTES - 4 - 8 - 4];
    with_checksum(&[&mark[..], &number.to_le_bytes()[..], &nothing].concat())
}

fn with_checksum(heading: &[u8]) -> Vec<u8> {
    [heading, &Hash256::double_sha256(heading).as_bytes()[..4]].concat()
}

/// `None` when one bit of it has changed.
fn read_heading(heading: &[u8; HEADING_BYTES]) -> Option<Heading> {
    let (said, _) = heading.split_last_chunk::<4>()?;
    if with_checksum(said) != heading {
        return None;
    }
    let (mark, said) = said.split_first_chunk()?;
    if mark == HOLE_MARK || mark == END_MARK {
        let number = u64::from_le_bytes(*said.first_chunk()?);
        let is_hole = mark == HOLE_MARK;
        return Some(if is_hole {
            Heading::Hole { length: number }
        } else {
            Heading::End { block_count: number }
        });
    }
    let (hash, length) = said.split_first_chunk()?;
    let hash = BlockHash::from_hash(Hash256::from_bytes(*hash));
    let length = usize::try_from(u32::from_le_bytes(length.try_into().ok()?)).ok()?;
    let is_right = mark == BLOCK_MARK && length <= MAX_RECORD_SIZE_BYTES;
    is_right.then_some(Heading::Block { hash, length })
}

fn is_heading(bytes: &[u8; HEADING_BYTES]) -> bool {
    read_heading(bytes).is_some()
}
