//! Follows the chain of a running node, from the files that it writes.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use bitcoin2050_block_files::{
    BlockDirectory, BlockFileNumber, BlockHash, IndexedBlock, NetworkMagic, NodeChain,
    order_by_header_links,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing changed yet: the news start after this block.
    Start,
    Came,
    /// Whatever you did when it came, undo it.
    Went,
}

/// What became of a block. Written as a line, `+ 121 5689…`, and read back from it: keep the last one that you treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct News {
    pub change: Change,
    pub height: usize,
    pub block_hash: BlockHash,
}

pub struct Follower {
    folder: PathBuf,
    magic: NetworkMagic,
    /// How many blocks must stand on another before it is said.
    blocks_on_top: usize,
    blocks_of_file: BTreeMap<BlockFileNumber, Vec<IndexedBlock>>,
    /// The hash of each block that was said, at its height.
    said: Vec<BlockHash>,
    /// Whether the chain was already longer than what was said, before any new block.
    starts_late: bool,
}

impl Follower {
    /// Reads the headers of the whole chain, once. `last_treated` is the last of the news that you treated before you stopped: the next
    /// ones start after it. Without it, the chain of now is the start.
    pub fn open(
        folder: &Path,
        magic: NetworkMagic,
        blocks_on_top: usize,
        last_treated: Option<News>,
    ) -> Result<Self, Box<dyn Error>> {
        // It refuses a folder that is not one of blocks, a node that prunes, and damaged files.
        NodeChain::open(folder, magic)?;
        let mut follower = Self {
            folder: folder.to_owned(),
            magic,
            blocks_on_top,
            blocks_of_file: BTreeMap::new(),
            said: Vec::new(),
            starts_late: last_treated.is_some(),
        };
        follower.read_new_files()?;
        // The chain comes from what was just read, and not from the opening: a block may have come in between.
        let chain = follower.chain()?;
        follower.said = match last_treated {
            None => chain,
            Some(news) => follower.chain_after(news, &chain)?,
        };
        Ok(follower)
    }

    /// The last block that was said. Keep it too: if you stop before anything new comes, the next start is from there.
    pub fn place(&self) -> Option<News> {
        let block_hash = *self.said.last()?;
        Some(News { change: Change::Start, height: self.said.len() - 1, block_hash })
    }

    /// What changed since the last call: first the blocks that went, the last one first, then those that came.
    pub fn news(&mut self) -> Result<Vec<News>, Box<dyn Error>> {
        let has_new_blocks = self.read_new_files()?;
        if !has_new_blocks && !std::mem::take(&mut self.starts_late) {
            return Ok(Vec::new());
        }
        let chain = self.chain()?;
        let pairs = self.said.iter().zip(&chain);
        let common = pairs.take_while(|(before, now)| before == now).count();
        let went = self.said.iter().copied().enumerate().skip(common).rev();
        let came = chain.iter().copied().enumerate().skip(common);
        let news = went
            .map(|(height, block_hash)| News { change: Change::Went, height, block_hash })
            .chain(came.map(|(height, block_hash)| News {
                change: Change::Came,
                height,
                block_hash,
            }))
            .collect();
        self.said = chain;
        Ok(news)
    }

    /// The chain with the most work, without the last blocks when they must wait.
    fn chain(&self) -> Result<Vec<BlockHash>, Box<dyn Error>> {
        let blocks = self.blocks_of_file.values().flatten().copied().collect();
        // A node that was killed may have left a longer piece of its old chain. The one that counts starts at the first block, which names
        // nothing before it.
        let starts_the_chain =
            |block: &IndexedBlock| block.previous_block_hash == BlockHash::default();
        let mut pieces = order_by_header_links(blocks).segments.into_iter();
        let chain = pieces.find(|piece| piece.blocks.first().is_some_and(starts_the_chain));
        let chain = chain.ok_or("the first block is no longer in the files")?;
        let count = chain.blocks.len().saturating_sub(self.blocks_on_top);
        Ok(chain.blocks.iter().take(count).map(|block| block.block_hash).collect())
    }

    /// The chain as it was once `last` was treated: up to this block when it came, up to the one before when it went. The block may have
    /// lost since: then its branch is gone back to where it left.
    fn chain_after(
        &self,
        last: News,
        chain: &[BlockHash],
    ) -> Result<Vec<BlockHash>, Box<dyn Error>> {
        let heights: HashMap<_, _> =
            chain.iter().enumerate().map(|(height, block_hash)| (*block_hash, height)).collect();
        let blocks = self.blocks_of_file.values().flatten();
        let previous: HashMap<_, _> =
            blocks.map(|block| (block.block_hash, block.previous_block_hash)).collect();
        let before = |block_hash: &BlockHash| {
            let unknown = || format!("this node has no block {}", last.block_hash);
            previous.get(block_hash).copied().ok_or_else(unknown)
        };

        let mut block_hash = match last.change {
            Change::Start | Change::Came => last.block_hash,
            Change::Went => before(&last.block_hash)?,
        };
        let mut branch = Vec::new();
        let height = loop {
            if let Some(height) = heights.get(&block_hash) {
                break *height;
            }
            branch.push(block_hash);
            block_hash = before(&block_hash)?;
        };
        let mut said = chain.get(..=height).unwrap_or_default().to_vec();
        said.extend(branch.iter().rev());
        Ok(said)
    }

    /// Reads again the last file, which the node is filling, and those after it. Tells whether there are new blocks.
    fn read_new_files(&mut self) -> Result<bool, Box<dyn Error>> {
        let directory = BlockDirectory::open(&self.folder, self.magic)?;
        let last_read = self.blocks_of_file.keys().next_back().copied();
        let mut has_new_blocks = false;
        for number in directory.file_numbers().iter().copied() {
            if last_read.is_some_and(|last_read| number < last_read) {
                continue;
            }
            let blocks = directory.scan_one_file(number).blocks;
            if self.blocks_of_file.get(&number) != Some(&blocks) {
                self.blocks_of_file.insert(number, blocks);
                has_new_blocks = true;
            }
        }
        Ok(has_new_blocks)
    }
}

impl News {
    /// The last one that you treated, or nothing the first time. A file that was changed is an error: started from now, the program would miss
    /// what came while it was stopped, without a word.
    pub fn read(path: &Path) -> Result<Option<Self>, String> {
        let in_file = |error: &dyn fmt::Display| format!("{}: {error}", path.display());
        match fs::read_to_string(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(in_file(&error)),
            Ok(line) => line.parse().map(Some).map_err(|error: String| in_file(&error)),
        }
    }

    /// Keeps this one for the next start. A cut of power, or a disk that is full, leaves this line or the one before, and never half of one.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let mut unfinished = path.as_os_str().to_owned();
        unfinished.push(".unfinished");
        let written = File::create(&unfinished).and_then(|mut file| {
            writeln!(file, "{self}")?;
            file.sync_all()?;
            fs::rename(&unfinished, path)
        });
        written.map_err(|error| format!("{}: {error}", path.display()))
    }
}

impl fmt::Display for News {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = match self.change {
            Change::Start => "at",
            Change::Came => "+",
            Change::Went => "-",
        };
        write!(formatter, "{sign} {} {}", self.height, self.block_hash)
    }
}

impl FromStr for News {
    type Err = String;

    fn from_str(line: &str) -> Result<Self, String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [sign, height, block_hash] = words.as_slice() else {
            return Err(format!("`{line}`: a sign, a height and a hash are expected"));
        };
        let change = match *sign {
            "at" => Change::Start,
            "+" => Change::Came,
            "-" => Change::Went,
            _ => return Err(format!("`{sign}` is no sign: it is at, + or -")),
        };
        let height = height.parse().map_err(|_| format!("`{height}` is no height"))?;
        let block_hash = block_hash.parse().map_err(|error| format!("{block_hash}: {error}"))?;
        Ok(News { change, height, block_hash })
    }
}
