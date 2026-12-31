//! A folder with one file for each block, a third smaller than it came: `113.block` is the block at height 113.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::Display;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bitcoin2050_block_codec::{
    BlockCompression, BlockLayout, CompressionLevel, SerializedReason, StoredLayout,
    read_stored_block, store_block,
};
use bitcoin2050_primitives::{Block, BlockIntegrity, TransactionEncoding};

use crate::whole_file::write_whole;

const ENDING: &str = "block";

pub struct Archive {
    folder: PathBuf,
}

impl Archive {
    pub fn in_folder(folder: &Path) -> Self {
        Self { folder: folder.to_owned() }
    }

    /// Packs a block and writes it. Gives its size, before and after. When another branch won, the new block takes the place of the one that
    /// was at this height.
    pub fn keep(&self, height: u32, block: &Block) -> Result<(usize, usize), Box<dyn Error>> {
        let bytes = block.encode(TransactionEncoding::WithWitness);
        let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
        let stored = store_block(&bytes, BlockLayout::PackedWhenSmaller, compression)?;
        if let StoredLayout::Serialized(SerializedReason::PackingRefused(why)) = stored.layout {
            return Err(format!("this is not a whole block: {why}").into());
        }
        write_whole(&self.path_of(height), &stored.record)?;
        Ok((bytes.len(), stored.record.len()))
    }

    /// The height of the last block that is here.
    pub fn last_height(&self) -> Result<Option<u32>, String> {
        Ok(self.heights()?.last().copied())
    }

    /// The block at this height, whole to its last signature.
    pub fn read(&self, height: u32) -> Result<Block, String> {
        let path = self.path_of(height);
        let record = match fs::read(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(self.what_is_there(height)?);
            }
            record => record.map_err(|error| named(&path, &error))?,
        };
        let bytes = read_stored_block(&record).map_err(|error| named(&path, &error))?;
        let block = Block::decode_exact(&bytes).map_err(|error| named(&path, &error))?;
        match block.integrity() {
            // A few blocks of the main network, before segwit began, speak of witnesses that they never had.
            BlockIntegrity::Whole | BlockIntegrity::WithoutItsWitnesses => Ok(block),
            BlockIntegrity::OtherTransactions | BlockIntegrity::OtherWitnesses => {
                Err(named(&path, &"its transactions are not those of this block"))
            }
        }
    }

    fn what_is_there(&self, wanted: u32) -> Result<String, String> {
        let heights = self.heights()?;
        let (Some(first), Some(last)) = (heights.first(), heights.last()) else {
            return Ok(named(&self.folder, &"there is no block yet"));
        };
        let words = format!("there is no block {wanted}, they go from {first} to {last}");
        Ok(named(&self.folder, &words))
    }

    /// Reads every block, and checks that each follows the one before. Gives the first height and how many there are.
    pub fn check(&self) -> Result<Option<(u32, usize)>, Box<dyn Error>> {
        let heights = self.heights()?;
        let mut faults = Vec::new();
        let mut before = None;
        for height in &heights {
            let block = match self.read(*height) {
                Ok(block) => block,
                Err(fault) => {
                    faults.push(fault);
                    before = Some((*height, None));
                    continue;
                }
            };
            match before {
                Some((last, _)) if last + 1 < *height => {
                    faults.push(match (last + 1, height - 1) {
                        (one, same) if one == same => format!("block {one} is missing"),
                        (first, last) => format!("the blocks {first} to {last} are missing"),
                    });
                }
                Some((_, Some(parent))) if parent != block.header.previous_block_hash => {
                    faults.push(format!("block {height} does not follow the one before"));
                }
                _ => {}
            }
            before = Some((*height, Some(block.block_hash())));
        }
        if !faults.is_empty() {
            return Err(faults.join("\n").into());
        }
        Ok(heights.first().map(|first| (*first, heights.len())))
    }

    fn heights(&self) -> Result<Vec<u32>, String> {
        let in_folder = |error| named(&self.folder, &error);
        let mut heights = Vec::new();
        for entry in fs::read_dir(&self.folder).map_err(in_folder)? {
            let path = entry.map_err(in_folder)?.path();
            let is_block = path.extension().is_some_and(|ending| ending == ENDING);
            let height: Option<u32> = path.file_stem().and_then(|name| name.to_str()?.parse().ok());
            heights.extend(height.filter(|_| is_block));
        }
        heights.sort_unstable();
        Ok(heights)
    }

    fn path_of(&self, height: u32) -> PathBuf {
        self.folder.join(format!("{height}.{ENDING}"))
    }
}

fn named(path: &Path, error: &dyn Display) -> String {
    format!("{}: {error}", path.display())
}
