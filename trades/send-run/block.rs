//! Some thousands of reads of a sequencer, in one block: all the names, then all the bases, then all the qualities, so that each is packed
//! beside its like. A block opens alone, and `zstd -d` opens it too.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::{BufRead, Read};

use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

pub const READS_IN_A_BLOCK: u32 = 8_192;
/// Long reads fill a block before there are 8,192 of them.
const ENOUGH_BYTES: usize = 8 << 20;
/// A read of more than this is a mistake in the file: the longest ones known are of some million bases.
const MOST_LINE_BYTES: u64 = 16 << 20;
/// What a block may open to: enough bytes, and one read more.
pub const MOST_OPENED_BYTES: u64 = (ENOUGH_BYTES as u64) + 3 * MOST_LINE_BYTES;
/// 3 of 22: the next ones take twice the time, for some hundredths less.
const LEVEL: i32 = 3;

/// The lines of some reads, a column for each kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub reads: u32,
    names: Vec<u8>,
    bases: Vec<u8>,
    qualities: Vec<u8>,
}

/// A FASTQ file, block after block.
pub struct Fastq<Source> {
    source: Source,
    line: u64,
}

impl<Source: BufRead> Fastq<Source> {
    pub fn new(source: Source) -> Self {
        Self { source, line: 0 }
    }

    /// The next block, nothing at the end. A read that is not four whole lines is refused with its line: a file that was cut on its way to
    /// the disk ends in the middle of one, and nobody must send it as whole.
    pub fn next_block(&mut self) -> Result<Option<Block>, String> {
        let mut block = Block::default();
        let (mut name, mut bases, mut plus, mut quality) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        while block.reads < READS_IN_A_BLOCK && block.opened_bytes() < ENOUGH_BYTES as u64 {
            if !self.line_into(&mut name)? {
                break;
            }
            let first = self.line;
            let is_whole = self.line_into(&mut bases)?
                && self.line_into(&mut plus)?
                && self.line_into(&mut quality)?;
            if !is_whole {
                return Err(format!("line {first}: this read is cut"));
            }
            let Some(name) = name.strip_prefix(b"@").filter(|_| plus == b"+\n") else {
                return Err(format!(
                    "line {first}: a read is `@name`, bases, `+` alone, qualities"
                ));
            };
            if bases.len() != quality.len() {
                return Err(format!("line {first}: this read has not as many qualities as bases"));
            }
            block.names.extend(name);
            block.bases.extend(&bases);
            block.qualities.extend(&quality);
            block.reads += 1;
        }
        Ok(Some(block).filter(|block| block.reads > 0))
    }

    /// One line with its end. Nothing at the end of the file, or when the end of the line is not there.
    fn line_into(&mut self, line: &mut Vec<u8>) -> Result<bool, String> {
        line.clear();
        let read = (&mut self.source).take(MOST_LINE_BYTES).read_until(b'\n', line);
        read.map_err(|error| error.to_string())?;
        if line.is_empty() {
            return Ok(false);
        }
        self.line += 1;
        if !line.ends_with(b"\n") {
            let is_long = line.len() as u64 == MOST_LINE_BYTES;
            let why = if is_long { "it is longer than a read can be" } else { "it is cut" };
            return Err(format!("line {}: {why}", self.line));
        }
        Ok(true)
    }
}

impl Block {
    pub fn opened_bytes(&self) -> u64 {
        (self.names.len() + self.bases.len() + self.qualities.len()) as u64
    }

    /// An ordinary zstd file.
    pub fn pack(&self) -> Result<Vec<u8>, String> {
        let level = CompressionLevel::new(LEVEL).map_err(|error| error.to_string())?;
        let columns = [&self.names[..], &self.bases, &self.qualities].concat();
        Ok(compress(&columns, &EncoderOptions::new(level)))
    }

    /// The reads as they were in their file. `opened_bytes` is what the signed list says: a small block that would open to more is stopped.
    pub fn open(packed: &[u8], reads: u32, opened_bytes: u64) -> Result<Vec<u8>, String> {
        const OTHER: &str = "it opens to something else than the list says";
        let limits = DecoderLimits::for_output(opened_bytes.min(MOST_OPENED_BYTES));
        let columns = decompress(packed, &limits, None).map_err(|error| error.to_string())?;
        let count = usize::try_from(reads).map_err(|_| OTHER)?;
        let lines: Vec<&[u8]> = columns.split_inclusive(|letter| *letter == b'\n').collect();
        if columns.len() as u64 != opened_bytes || lines.len() != 3 * count {
            return Err(OTHER.to_owned());
        }
        let mut text = Vec::with_capacity(columns.len() + 3 * count);
        for read in 0..count {
            let [name, bases, quality] = [0, 1, 2].map(|column| lines[column * count + read]);
            text.extend([b"@", name, bases, b"+\n", quality].concat());
        }
        Ok(text)
    }
}
