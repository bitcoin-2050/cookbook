//! A delivery: the blocks of some samples, one after the other in a file, and beside it the list that the centre signed. One hash of 64
//! digits stands for all of it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

use crate::block::{Block, Fastq, MOST_OPENED_BYTES};
use crate::files::{Readers, named, read_small, write_new};

/// Ties a signature to the deliveries of this centre. Write your own.
const CONTEXT: &[u8] = b"delivery of my-sequencing-centre v1";
const FIRST_LINE: &str = "delivery v1";
const SIGNED: &str = "signed ";
const MOST_NAME_BYTES: usize = 60;
/// Half a million blocks: one or two terabytes of reads.
pub const MOST_LIST_BYTES: usize = 64 << 20;

pub type Digest = [u8; 32];

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub sample: String,
    pub reads: u32,
    pub opened_bytes: u64,
    pub packed_bytes: u64,
    /// The SHA-256 of the block, as it is in the file.
    pub sha256: Digest,
}

impl Entry {
    fn line(&self) -> String {
        let Self { sample, reads, opened_bytes, packed_bytes, sha256 } = self;
        format!("{sample} {reads} {opened_bytes} {packed_bytes} {}\n", hex::encode(sha256))
    }

    fn read(line: &str) -> Option<Self> {
        let words: Vec<&str> = line.split(' ').collect();
        let [sample, reads, opened, packed, sha256] = words[..] else { return None };
        let entry = Self {
            sample: sample.to_owned(),
            reads: reads.parse().ok()?,
            opened_bytes: opened.parse().ok()?,
            packed_bytes: packed.parse().ok()?,
            sha256: hex::decode(sha256).ok()?.try_into().ok()?,
        };
        // No block is ever larger packed than twice what it opens to.
        let is_possible = entry.opened_bytes <= MOST_OPENED_BYTES
            && (1..=2 * MOST_OPENED_BYTES).contains(&entry.packed_bytes);
        is_possible.then_some(entry)
    }

    pub fn is_right(&self, block: &[u8]) -> bool {
        Sha256::digest(block) == self.sha256
    }
}

/// What the centre signed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub run: String,
    /// The hospital: a delivery that was made for another one is refused.
    pub hospital: String,
    pub blocks: Vec<Entry>,
    /// The SHA-256 of the text above the signature: what is told by another way.
    pub line: Digest,
}

impl List {
    fn sign(
        (run, hospital): (&str, &str),
        blocks: &[Entry],
        key: &SecretKey,
    ) -> Result<(Digest, String), String> {
        let blocks: String = blocks.iter().map(Entry::line).collect();
        let text = format!("{FIRST_LINE}\n{run} {hospital}\n{blocks}");
        let line = Sha256::digest(text.as_bytes());
        let signature = sign_stateless(&line, CONTEXT, key, None);
        let signature = signature.map_err(|error| error.to_string())?;
        Ok((line, format!("{text}{SIGNED}{}\n", hex::encode(signature.as_bytes()))))
    }

    /// Believes nothing of a list before its signature is good.
    pub fn read(signed: &str, public_key: &[u8]) -> Result<Self, String> {
        const DAMAGED: &str = "this list is damaged, or was not signed by this centre";
        let end = signed.rfind(SIGNED).ok_or(DAMAGED)?;
        let (text, signature) = signed.split_at(end);
        let signature = signature.strip_prefix(SIGNED).map(str::trim_end).ok_or(DAMAGED)?;
        let signature = hex::decode(signature).map_err(|_| DAMAGED)?;
        let line = Sha256::digest(text.as_bytes());
        verify(&line, &signature, CONTEXT, public_key).map_err(|_| DAMAGED)?;
        let mut lines = text.lines();
        let head = lines.next().filter(|first| *first == FIRST_LINE).and_then(|_| lines.next());
        let (run, hospital) = head.and_then(|head| head.split_once(' ')).ok_or(DAMAGED)?;
        let blocks = lines.map(Entry::read).collect::<Option<_>>().ok_or(DAMAGED)?;
        Ok(Self { run: run.to_owned(), hospital: hospital.to_owned(), blocks, line })
    }

    /// For the centre, that only gives what it signed: where each block begins, and its length.
    pub fn places_without_a_key(signed: &str) -> Option<Vec<(u64, u64)>> {
        let text = &signed[..signed.rfind(SIGNED)?];
        let blocks = text.lines().skip(2).map(Entry::read).collect::<Option<Vec<_>>>()?;
        let place = |end: &mut u64, block: Entry| {
            *end += block.packed_bytes;
            Some((*end - block.packed_bytes, block.packed_bytes))
        };
        Some(blocks.into_iter().scan(0, place).collect())
    }

    /// Where each block begins in the file, with its number from 1 on.
    pub fn places(&self) -> impl Iterator<Item = (usize, u64, &Entry)> {
        self.blocks.iter().scan((0, 0), |(number, end), block| {
            let start = *end;
            (*number, *end) = (*number + 1, start + block.packed_bytes);
            Some((*number, start, block))
        })
    }

    pub fn packed_bytes(&self) -> u64 {
        self.blocks.iter().map(|block| block.packed_bytes).sum()
    }
}

/// A name becomes a name of file: plain letters, and nothing that leads to another folder.
pub fn check_name(name: &str) -> Result<(), String> {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_".contains(letter);
    if name.is_empty() || name.len() > MOST_NAME_BYTES || !name.chars().all(is_plain) {
        return Err(format!("{name:?}: a name has letters, digits, - and _"));
    }
    Ok(())
}

/// `run-17.zst` and `run-17.list` in a folder.
pub struct Delivery {
    pub blocks: PathBuf,
    pub list: PathBuf,
}

impl Delivery {
    pub fn at(folder: &Path, run: &str) -> Result<Self, String> {
        check_name(run)?;
        let file = |ending| folder.join(format!("{run}.{ending}"));
        Ok(Self { blocks: file("zst"), list: file("list") })
    }

    /// Packs the samples, with every processor, and signs the list: its line is to be told by another way. The list comes last: without it, there is
    /// no delivery.
    pub fn pack(
        &self,
        run: &str,
        hospital: &str,
        samples: &[PathBuf],
        key: &SecretKey,
    ) -> Result<List, String> {
        check_name(hospital)?;
        refuse_two_of_one_name(samples)?;
        let mut entries = Vec::new();
        write_new(&self.blocks, Readers::OwnerOnly, |file| {
            for sample in samples {
                let packed = pack_sample(sample, file);
                entries.extend(packed.map_err(std::io::Error::other)?);
            }
            Ok(())
        })?;
        let (line, signed) = List::sign((run, hospital), &entries, key)?;
        write_new(&self.list, Readers::OwnerOnly, |file| file.write_all(signed.as_bytes()))?;
        Ok(List { run: run.to_owned(), hospital: hospital.to_owned(), blocks: entries, line })
    }

    /// The signed list. `expected` is the line that the centre told by another way: a delivery of last month, signed in its day, has another one.
    pub fn read_list(&self, public_key: &[u8], expected: Option<&Digest>) -> Result<List, String> {
        let signed = read_small(&self.list, MOST_LIST_BYTES)?;
        let list = List::read(&String::from_utf8_lossy(&signed), public_key);
        let list = list.map_err(|why| named(&self.list, &why))?;
        if expected.is_some_and(|expected| *expected != list.line) {
            return Err(named(&self.list, &"this is not the line that the centre told"));
        }
        Ok(list)
    }

    /// Reads every block again, and gives the numbers of those that are not as the list says.
    pub fn damaged(&self, list: &List) -> Result<Vec<usize>, String> {
        let mut file = File::open(&self.blocks).map_err(|error| named(&self.blocks, &error))?;
        let mut damaged = Vec::new();
        for (number, start, block) in list.places() {
            let bytes = block_at(&mut file, start, block.packed_bytes);
            let bytes = bytes.map_err(|error| named(&self.blocks, &error))?;
            if !block.is_right(&bytes) {
                damaged.push(number);
            }
        }
        Ok(damaged)
    }

    /// The reads of one sample, as they were in its file. No other block is opened.
    pub fn reads(&self, list: &List, sample: &str, out: &mut dyn Write) -> Result<u64, String> {
        let mut file = File::open(&self.blocks).map_err(|error| named(&self.blocks, &error))?;
        let mut reads = 0;
        for (number, start, block) in list.places().filter(|(_, _, block)| block.sample == sample) {
            let bytes = block_at(&mut file, start, block.packed_bytes);
            let bytes = bytes.map_err(|error| named(&self.blocks, &error))?;
            if !block.is_right(&bytes) {
                return Err(format!("block {number} is damaged: take the delivery again"));
            }
            let text = Block::open(&bytes, block.reads, block.opened_bytes);
            let text = text.map_err(|why| format!("block {number}: {why}"))?;
            out.write_all(&text).map_err(|error| error.to_string())?;
            reads += u64::from(block.reads);
        }
        if reads == 0 { Err(format!("there is no sample {sample} in it")) } else { Ok(reads) }
    }
}

/// The bytes of a block. Fewer when the file ends before, and none after its end.
pub fn block_at(file: &mut File, start: u64, length: u64) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The sample has the name of its file.
fn sample_of(path: &Path) -> Result<&str, String> {
    let sample = path.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
    check_name(sample).map_err(|why| named(path, &why))?;
    Ok(sample)
}

/// Before the first read, and not after hours of them: `monday/S-7.fastq` and `friday/S-7.fastq` would make one sample, and a patient would get the reads of
/// somebody else, signed.
fn refuse_two_of_one_name(samples: &[PathBuf]) -> Result<(), String> {
    let mut seen = BTreeMap::new();
    for path in samples {
        let sample = sample_of(path)?;
        if let Some(first) = seen.insert(sample, path) {
            let (first, second) = (first.display(), path.display());
            return Err(format!(
                "{first} and {second} would both be the sample {sample}, and their reads would be mixed: give each its own name"
            ));
        }
    }
    Ok(())
}

/// One FASTQ file, as many blocks at a time as there are processors.
fn pack_sample(path: &Path, out: &mut File) -> Result<Vec<Entry>, String> {
    let sample = sample_of(path)?;
    let file = File::open(path).map_err(|error| named(path, &error))?;
    let mut fastq = Fastq::new(BufReader::with_capacity(1 << 20, file));
    let processors = thread::available_parallelism().map_or(1, usize::from);
    let mut entries = Vec::new();
    loop {
        let blocks: Result<Vec<Block>, String> =
            (0..processors).filter_map(|_| fastq.next_block().transpose()).collect();
        let blocks = blocks.map_err(|why| named(path, &why))?;
        if blocks.is_empty() {
            break;
        }
        for (block, packed) in blocks.iter().zip(pack_all(&blocks)) {
            let packed = packed?;
            out.write_all(&packed).map_err(|error| error.to_string())?;
            entries.push(Entry {
                sample: sample.to_owned(),
                reads: block.reads,
                opened_bytes: block.opened_bytes(),
                packed_bytes: packed.len() as u64,
                sha256: Sha256::digest(&packed),
            });
        }
    }
    if entries.is_empty() {
        return Err(named(path, &"there is no read in it"));
    }
    Ok(entries)
}

fn pack_all(blocks: &[Block]) -> Vec<Result<Vec<u8>, String>> {
    thread::scope(|scope| {
        let packing: Vec<_> = blocks.iter().map(|block| scope.spawn(|| block.pack())).collect();
        let stopped = |_| Err("a thread stopped".to_owned());
        packing.into_iter().map(|one| one.join().unwrap_or_else(stopped)).collect()
    })
}
