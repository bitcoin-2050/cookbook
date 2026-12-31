//! Takes the sound blocks out of damaged files, and says where each damage is.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cell::OnceCell;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_block_files::{
    BlockDirectory, BlockFileNumber, BlockHash, FileEnd, FileScanOutcome, NetworkMagic,
    RECORD_HEADER_SIZE_BYTES, encode_record,
};
use bitcoin2050_consensus::{Network, NetworkParameters, check_proof_of_work, derive_target};
use bitcoin2050_primitives::{BlockHeader, BlockIntegrity, BlockView, ByteReader};

/// Nodes start another file there.
const MAX_FILE_BYTES: usize = 128 << 20;
/// What is lost around a place that the disk cannot read.
const PIECE_BYTES: usize = 4096;
const HEADER_BYTES: usize = 80;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rescue {
    pub saved: usize,
    /// The places of the files that are not as the node wrote them.
    pub damaged: usize,
    /// Those of them where the block could be saved all the same.
    pub mended: usize,
    /// The places of the chain where one block or several are missing.
    pub holes: usize,
}

/// Copies the sound blocks in a new folder, and calls `say` for each thing that is damaged or missing. The files are read once: a
/// disk that fails may not give them twice.
pub fn rescue(
    directory: &BlockDirectory,
    network: Network,
    new_folder: &Path,
    mut say: impl FnMut(String),
) -> Result<Rescue, Box<dyn Error>> {
    if new_folder.try_exists()? {
        return Err(format!("{}: it is there already", new_folder.display()).into());
    }
    let unfinished = with_ending(new_folder, ".unfinished");
    fs::create_dir(&unfinished).map_err(|error| format!("{}: {error}", unfinished.display()))?;
    let mut writer = BlockWriter::new(&unfinished, directory.magic())?;

    let mut saved: HashMap<BlockHash, Saved> = HashMap::new();
    let older = OlderWriting::new(directory);
    // Blocks that the node itself has forgotten: nothing is missing before them.
    let mut forgotten: HashSet<BlockHash> = HashSet::new();
    let (mut damaged, mut mended) = (0, 0);
    for number in directory.file_numbers().iter().copied() {
        let (bytes, end) = readable_bytes(directory, number, &mut say)?;
        let file = DamagedFile { bytes: &bytes, end, magic: directory.magic(), network };
        file.for_each_block(|found| {
            match found {
                Ok(SoundBlock { start, header, is_well_announced, has_its_signatures, bytes }) => {
                    let block_hash = header.block_hash();
                    let follows_nothing = !saved.contains_key(&header.previous_block_hash);
                    if follows_nothing && older.holds(number, start) {
                        forgotten.insert(block_hash);
                    }
                    if !is_well_announced && !older.holds(number, start) {
                        (damaged, mended) = (damaged + 1, mended + 1);
                        let end = start + RECORD_HEADER_SIZE_BYTES;
                        say(format!(
                            "{number}, from byte {start} to byte {end}: what announces block {block_hash} is damaged, and the block is saved"
                        ));
                    }
                    // A node may have written a block twice.
                    if let Entry::Vacant(place_for_it) = saved.entry(block_hash) {
                        let place = writer.write(bytes)?;
                        let previous = header.previous_block_hash;
                        place_for_it.insert(Saved { previous, from: (number, start), place });
                        if !has_its_signatures {
                            say(format!(
                                "block {block_hash}: saved, it came without its signatures"
                            ));
                        }
                    }
                }
                Err(Damage { start, end, reason }) => {
                    if !older.holds(number, start) {
                        damaged += 1;
                        say(format!("{number}, from byte {start} to byte {end}: {reason}"));
                    }
                }
            }
            Ok(())
        })?;
    }
    writer.finish()?;
    drop(writer); // Windows gives no new name to a folder while one of its files is open
    for (block_hash, Saved { from: (number, start), .. }) in mend_headers(&mut saved, &unfinished)?
    {
        (damaged, mended) = (damaged + 1, mended + 1);
        let start = start + RECORD_HEADER_SIZE_BYTES;
        let end = start + HEADER_BYTES;
        say(format!(
            "{number}, from byte {start} to byte {end}: one byte of the header of block {block_hash} has changed, and it is put back"
        ));
    }
    if saved.is_empty() {
        fs::remove_dir_all(&unfinished)?;
        return Err("no block can be read".into());
    }
    fs::rename(&unfinished, new_folder)?;

    let mut holes = holes_in(&saved);
    holes.retain(|(block_hash, _)| !forgotten.contains(block_hash));
    for (block_hash, previous) in &holes {
        say(format!("a hole in the chain: {previous} is missing, just before {block_hash}"));
    }
    Ok(Rescue { saved: saved.len(), damaged, mended, holes: holes.len() })
}

/// Where a block that was saved comes from, and where it is now.
#[derive(Clone, Copy)]
struct Saved {
    /// The name of the block before it.
    previous: BlockHash,
    /// The damaged file, and where its record starts there.
    from: (BlockFileNumber, usize),
    /// The new file, and where the block starts in it.
    place: (BlockFileNumber, u64),
}

/// On a test network, half of the headers that change still have a proof of work, and pass for those of another block. The block after it gives the true
/// name of each: when a header with one other byte has this name, that is what it was. Gives the blocks that were put right.
fn mend_headers(
    saved: &mut HashMap<BlockHash, Saved>,
    folder: &Path,
) -> Result<Vec<(BlockHash, Saved)>, Box<dyn Error>> {
    let missing: HashSet<BlockHash> =
        holes_in(saved).into_iter().map(|(_, missing)| missing).collect();
    if missing.is_empty() {
        return Ok(Vec::new());
    }
    let followed: HashSet<BlockHash> = saved.values().map(|block| block.previous).collect();
    let never_followed: Vec<(BlockHash, Saved)> = saved
        .iter()
        .filter(|(block_hash, _)| !followed.contains(*block_hash))
        .map(|(block_hash, block)| (*block_hash, *block))
        .collect();
    let mut mended = Vec::new();
    for (false_name, block) in never_followed {
        let (number, start) = block.place;
        let path = folder.join(number.to_string());
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;
        let mut header = [0; HEADER_BYTES];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut header)?;
        if let Some(right) = with_one_other_byte(header, &missing) {
            file.seek(SeekFrom::Start(start))?;
            file.write_all(&right.encode())?;
            file.sync_all()?;
            saved.remove(&false_name);
            let block = Saved { previous: right.previous_block_hash, ..block };
            saved.insert(right.block_hash(), block);
            mended.push((right.block_hash(), block));
        }
    }
    mended.sort_by_key(|(_, block)| block.from);
    Ok(mended)
}

/// This header with one byte changed, when it then has one of these names.
fn with_one_other_byte(
    mut header: [u8; HEADER_BYTES],
    names: &HashSet<BlockHash>,
) -> Option<BlockHeader> {
    for place in 0..HEADER_BYTES {
        let read = header[place];
        for byte in 0..=u8::MAX {
            header[place] = byte;
            let tried = BlockHeader::decode_exact(&header).ok()?;
            if names.contains(&tried.block_hash()) {
                return Some(tried);
            }
        }
        header[place] = read;
    }
    None
}

/// The blocks that follow one that was not saved, each with the name of the missing one.
fn holes_in(saved: &HashMap<BlockHash, Saved>) -> Vec<(BlockHash, BlockHash)> {
    let nothing = BlockHash::default(); // what the first block of a chain follows
    let is_hole = |previous: &BlockHash| *previous != nothing && !saved.contains_key(previous);
    let blocks = saved.iter().map(|(block_hash, block)| (*block_hash, block.previous));
    let mut holes: Vec<_> = blocks.filter(|(_, previous)| is_hole(previous)).collect();
    holes.sort();
    holes
}

/// One file, whole in the memory, without its mask.
struct DamagedFile<'bytes> {
    bytes: &'bytes [u8],
    /// Where the zeros start that a node keeps at the end of its last file, for the blocks to come.
    end: usize,
    magic: NetworkMagic,
    network: Network,
}

struct SoundBlock<'bytes> {
    start: usize,
    header: BlockHeader,
    /// Whether the four bytes and the size before it are those that a node writes.
    is_well_announced: bool,
    has_its_signatures: bool,
    bytes: &'bytes [u8],
}

struct Damage {
    start: usize,
    end: usize,
    reason: String,
}

impl<'bytes> DamagedFile<'bytes> {
    /// Calls `found` for all that the file holds, from its start to its end.
    fn for_each_block(
        &self,
        mut found: impl FnMut(Result<SoundBlock<'bytes>, Damage>) -> Result<(), Box<dyn Error>>,
    ) -> Result<(), Box<dyn Error>> {
        let mut start = 0;
        while start < self.end {
            match self.block_at(start) {
                Ok(block) => {
                    start += RECORD_HEADER_SIZE_BYTES + block.bytes.len();
                    found(Ok(block))?;
                }
                Err(reason) => {
                    let next = self.next_block_after(start).unwrap_or(self.end);
                    found(Err(Damage { start, end: next, reason }))?;
                    start = next;
                }
            }
        }
        Ok(())
    }

    /// The block announced at `start`. What announces it, four bytes and a size, is not trusted: a whole block says where it ends, and
    /// is saved even when these eight bytes are damaged.
    fn block_at(&self, start: usize) -> Result<SoundBlock<'bytes>, String> {
        let nothing = if self.is_announced_at(start) {
            "a block whose header is damaged"
        } else {
            "nothing that can be read"
        };
        let bytes = self.bytes.get(start + RECORD_HEADER_SIZE_BYTES..).ok_or(nothing)?;
        let header = bytes.get(..HEADER_BYTES).map(BlockHeader::decode_exact).ok_or(nothing)?;
        let header = header.map_err(|_| nothing)?;
        // A header with one bit changed has another hash, which is not below the target. On `regtest` alone, one hash out of two is.
        check_proof_of_work(&header, NetworkParameters::for_network(self.network))
            .map_err(|_| nothing)?;

        let damaged = |part| format!("block {}: its {part} are damaged", header.block_hash());
        let mut reader = ByteReader::new(bytes);
        let block = BlockView::decode(&mut reader).map_err(|_| damaged("transactions"))?;
        let has_its_signatures = match block.integrity() {
            BlockIntegrity::Whole => true,
            BlockIntegrity::WithoutItsWitnesses => false,
            BlockIntegrity::OtherTransactions => return Err(damaged("transactions")),
            BlockIntegrity::OtherWitnesses => return Err(damaged("signatures")),
        };
        let bytes = bytes.get(..reader.consumed_bytes()).ok_or(nothing)?;
        let size = self.bytes.get(start + 4..start + RECORD_HEADER_SIZE_BYTES);
        let is_its_size =
            u32::try_from(bytes.len()).is_ok_and(|length| size == Some(&length.to_le_bytes()[..]));
        let is_well_announced = self.is_announced_at(start) && is_its_size;
        Ok(SoundBlock { start, header, is_well_announced, has_its_signatures, bytes })
    }

    /// Where the next block starts. It is looked for right after the start of a damaged one, since the size that this one gives may be
    /// false. What announces the next one may be damaged too: then it is a sound block that says where it is.
    fn next_block_after(&self, start: usize) -> Option<usize> {
        (start + 1..self.end).find(|place| {
            self.has_a_header_at(*place)
                && (self.is_announced_at(*place) || self.block_at(*place).is_ok())
        })
    }

    fn is_announced_at(&self, start: usize) -> bool {
        self.bytes.get(start..start + 4) == Some(self.magic.as_bytes())
    }

    /// Whether a header with its proof of work stands there. Its difficulty comes first: nearly nowhere else are four bytes a possible one,
    /// and a hash takes longer.
    fn has_a_header_at(&self, start: usize) -> bool {
        let rules = NetworkParameters::for_network(self.network);
        let header_start = start + RECORD_HEADER_SIZE_BYTES;
        let bytes = self.bytes.get(header_start..header_start + HEADER_BYTES);
        let Some(header) = bytes.and_then(|bytes| BlockHeader::decode_exact(bytes).ok()) else {
            return false;
        };
        derive_target(header.bits, rules).is_ok() && check_proof_of_work(&header, rules).is_ok()
    }
}

/// What a killed node left in its files: it forgot its last blocks, and wrote others over them. What stands after these is no damage. The
/// crate proves it with the other files, which are read for that only when something seems wrong.
struct OlderWriting<'directory> {
    directory: &'directory BlockDirectory,
    starts: OnceCell<HashMap<BlockFileNumber, u64>>,
}

impl<'directory> OlderWriting<'directory> {
    fn new(directory: &'directory BlockDirectory) -> Self {
        Self { directory, starts: OnceCell::new() }
    }

    fn holds(&self, number: BlockFileNumber, place: usize) -> bool {
        let starts = self.starts.get_or_init(|| {
            let files = self.directory.scan_all_files().into_iter();
            let start_of = |file: FileScanOutcome| match file.scan.end {
                FileEnd::Leftover { offset_bytes } => Some((file.file_number, offset_bytes)),
                _ => None,
            };
            files.filter_map(start_of).collect()
        });
        starts
            .get(&number)
            .is_some_and(|start| u64::try_from(place).is_ok_and(|place| place >= *start))
    }
}

/// The bytes of a file, without their mask, and where the zeros of its end start. What the disk cannot read is named.
fn readable_bytes(
    directory: &BlockDirectory,
    number: BlockFileNumber,
    say: &mut impl FnMut(String),
) -> Result<(Vec<u8>, usize), Box<dyn Error>> {
    let mut file = directory.open_file(number).map_err(|error| format!("{number}: {error}"))?;
    let length = usize::try_from(file.metadata()?.len())?;
    let mut bytes = read_around_faults(&mut file, length, |start, error| {
        say(format!("{number}, from byte {start}: the disk cannot read this place: {error}"));
    });
    let end = bytes.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1);
    directory.key().apply(&mut bytes, 0);
    Ok((bytes, end))
}

/// Reads all at once, and piece by piece where that fails.
pub fn read_around_faults(
    file: &mut (impl Read + Seek),
    length: usize,
    mut say: impl FnMut(usize, io::Error),
) -> Vec<u8> {
    let mut bytes = vec![0; length];
    if file.read_exact(&mut bytes).is_ok() {
        return bytes;
    }
    let mut was_readable = true;
    for (number, piece) in bytes.chunks_mut(PIECE_BYTES).enumerate() {
        let start = number * PIECE_BYTES;
        let read = file.seek(SeekFrom::Start(start as u64)).and_then(|_| file.read_exact(piece));
        let is_readable = read.is_ok();
        if let Err(error) = read {
            piece.fill(0);
            if was_readable {
                say(start, error); // one line for places that follow one another
            }
        }
        was_readable = is_readable;
    }
    bytes
}

/// Writes `blk00000.dat` and those after it, as a node does, without a mask.
struct BlockWriter {
    folder: PathBuf,
    magic: NetworkMagic,
    file_number: u32,
    file: BufWriter<File>,
    file_bytes: usize,
}

impl BlockWriter {
    fn new(folder: &Path, magic: NetworkMagic) -> Result<Self, Box<dyn Error>> {
        let file = Self::create(folder, 0)?;
        Ok(Self { folder: folder.to_owned(), magic, file_number: 0, file, file_bytes: 0 })
    }

    fn create(folder: &Path, number: u32) -> Result<BufWriter<File>, Box<dyn Error>> {
        Ok(BufWriter::new(File::create_new(folder.join(BlockFileNumber(number).to_string()))?))
    }

    /// Gives the file, and where the block starts in it.
    fn write(&mut self, block: &[u8]) -> Result<(BlockFileNumber, u64), Box<dyn Error>> {
        let record = encode_record(self.magic, block)?;
        if self.file_bytes + record.len() > MAX_FILE_BYTES {
            self.finish()?;
            self.file_number += 1;
            self.file = Self::create(&self.folder, self.file_number)?;
            self.file_bytes = 0;
        }
        self.file.write_all(&record)?;
        let start = u64::try_from(self.file_bytes + RECORD_HEADER_SIZE_BYTES)?;
        self.file_bytes += record.len();
        Ok((BlockFileNumber(self.file_number), start))
    }

    fn finish(&mut self) -> Result<(), Box<dyn Error>> {
        self.file.flush()?;
        Ok(self.file.get_ref().sync_all()?)
    }
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(ending);
    PathBuf::from(name)
}
