//! The smallest form of a folder of blocks, for what is seldom read.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_block_codec::{MAX_PACKED_SIZE_BYTES, decode_block, encode_block};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::new_file::{NewFile, named};
use crate::whole_block::hash_of_whole;

/// An archive is written once and seldom read: a high level trades time for space.
const ARCHIVE_LEVEL: i32 = 19;

/// Bytes that are not a whole block are refused, and so is a block where one bit has changed, in a signature too: this is the last day when
/// another copy is easy to find.
///
/// To read blocks back three times faster, for 3 % more room: `store_block` and `read_stored_block`.
pub fn pack(block: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    hash_of_whole(block)?;
    let options = EncoderOptions::new(CompressionLevel::new(ARCHIVE_LEVEL)?);
    Ok(compress(&encode_block(block)?, &options))
}

pub fn unpack(record: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let limits = DecoderLimits::for_output(MAX_PACKED_SIZE_BYTES as u64);
    let packed = decompress(record, &limits, None)?;
    let block = decode_block(&packed)?;
    hash_of_whole(&block)?;
    Ok(block)
}

/// Gives the new bytes of a file, or says why it cannot.
pub type Rewrite = fn(&[u8]) -> Result<Vec<u8>, Box<dyn Error>>;

/// Whether the new file, second, holds the same block as the old one.
pub type HoldsTheSame = fn(&[u8], &[u8]) -> Result<bool, Box<dyn Error>>;

/// Writes the other form of one file beside it, reads it again from the disk, and only then removes the file. Gives the two sizes. A run that
/// was stopped just before this last step is finished by the next one. Call it while you `hold` the folder: another program that goes the other
/// way would remove the file that this one leaves.
pub fn replace(
    source: &Path,
    ending: &str,
    rewrite: Rewrite,
    holds_the_same: HoldsTheSame,
) -> Result<(usize, usize), Box<dyn Error>> {
    let in_source = |error| format!("{}: {error}", source.display());
    let other = source.with_extension(ending);
    let before = fs::read(source).map_err(|error| named(source, &error))?;
    let is_the_same = |after: &Vec<u8>| holds_the_same(&before, after).unwrap_or(false);
    if let Some(after) = fs::read(&other).ok().filter(is_the_same) {
        fs::remove_file(source).map_err(|error| named(source, &error))?;
        return Ok((before.len(), after.len()));
    }
    let after = rewrite(&before).map_err(in_source)?;
    let mut file = NewFile::create_like(&other, &fs::metadata(source)?)?;
    file.write_all(&after)?;
    if !holds_the_same(&before, &written_in(file.file())?).map_err(in_source)? {
        return Err(in_source("it does not come back the same".into()).into());
    }
    file.keep()?;
    fs::remove_file(source).map_err(|error| named(source, &error))?;
    Ok((before.len(), after.len()))
}

fn written_in(mut file: &File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.rewind()?;
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn files_ending_in(folder: &Path, ending: &str) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let path = entry.map_err(|error| named(folder, &error))?.path();
        if path.extension() == Some(OsStr::new(ending)) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}
