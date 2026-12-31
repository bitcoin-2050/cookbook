//! A chain of headers, checked by every rule of its network from the first block to the last.

#![allow(dead_code, reason = "each recipe takes what it needs")]

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, ChainParameters, HeaderContext, U256, UnixTimeSeconds,
    check_header,
};
use bitcoin2050_primitives::{BlockHash, BlockHeader, ChainWork, hex};

/// The last blocks of a chain can still be replaced, and what was drawn from them.
const BLOCKS_TO_WAIT_FOR: usize = 6;

/// Headers that follow one another and break no rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedChain {
    pub headers: Vec<BlockHeader>,
    /// How many hashes it took to make them all.
    pub work: ChainWork,
    /// Whether they hold the least work that the whole chain of this network has. An easy chain of one's own is quickly made.
    pub is_whole: bool,
}

impl CheckedChain {
    /// `now` is your clock: a header more than two hours ahead of it is refused today, and good tomorrow.
    pub fn check(
        headers: Vec<BlockHeader>,
        network: &ChainParameters,
        now: UnixTimeSeconds,
    ) -> Result<Self, String> {
        let first = headers.first().ok_or("no header")?;
        // Nothing comes before the first header: it is known, not checked.
        if first.block_hash() != network.genesis_block_hash() {
            return Err("the first header is not that of this network".to_owned());
        }
        let mut accepted = vec![AncestorHeader::from(first)];
        let (mut last_hash, mut work) = (first.block_hash(), ChainWork::of_target(first.bits));
        for (parent_height, header) in (0..).zip(headers.iter().skip(1)) {
            let height = parent_height + 1;
            if header.previous_block_hash != last_hash {
                return Err(format!("header {height} does not follow header {parent_height}"));
            }
            let context = HeaderContext {
                network: network.consensus(),
                parent_height: BlockHeight::new(parent_height),
                ancestry: &accepted,
                current_time: now,
            };
            check_header(header, &context)
                .map_err(|error| format!("header {height}: {}", error.explanation()))?;
            accepted.push(AncestorHeader::from(header));
            last_hash = header.block_hash();
            work = work.plus(ChainWork::of_target(header.bits));
        }
        let is_whole = U256::from(work) >= network.minimum_chain_work();
        Ok(Self { headers, work, is_whole })
    }

    /// The same, when only the real chain will do: for money, for a draw, for what others will rely on.
    pub fn check_whole(
        headers: Vec<BlockHeader>,
        network: &ChainParameters,
        now: UnixTimeSeconds,
    ) -> Result<Self, String> {
        let chain = Self::check(headers, network, now)?;
        if !chain.is_whole {
            return Err("these headers are not the whole chain, or not the real one".to_owned());
        }
        Ok(chain)
    }

    /// The height of the last block. The first one is 0.
    pub fn height(&self) -> usize {
        self.headers.len().saturating_sub(1)
    }

    pub fn hash_at(&self, height: usize) -> Option<BlockHash> {
        self.headers.get(height).map(BlockHeader::block_hash)
    }
}

/// The hash of the block of the draw, once nobody can replace it any more.
pub fn block_of_the_draw(chain: &CheckedChain, height: usize) -> Result<BlockHash, String> {
    let (last, wanted) = (chain.height(), height.saturating_add(BLOCKS_TO_WAIT_FOR));
    match chain.hash_at(height) {
        Some(hash) if wanted <= last => Ok(hash),
        _ => Err(format!("too early: wait for block {wanted}, the last one here is {last}")),
    }
}

/// A file with one header a line, in hexadecimal, as nodes give them with `getblockheader <hash> false`.
pub fn read_headers(path: &Path) -> Result<Vec<BlockHeader>, String> {
    let named = |error: std::io::Error| format!("{}: {error}", path.display());
    let lines = BufReader::new(File::open(path).map_err(named)?).lines();
    let mut headers = Vec::new();
    for (number, line) in (1..).zip(lines) {
        let line = line.map_err(named)?;
        if line.trim().is_empty() {
            continue;
        }
        let bytes = hex::decode(line.trim()).ok();
        let header = bytes.and_then(|bytes| BlockHeader::decode_exact(&bytes).ok());
        headers.push(header.ok_or_else(|| {
            format!("{}, line {number}: not a header in hexadecimal", path.display())
        })?);
    }
    Ok(headers)
}

pub fn parameters_of(network: &str) -> Result<&'static ChainParameters, String> {
    match network {
        "mainnet" => Ok(&ChainParameters::MAINNET),
        "testnet4" => Ok(&ChainParameters::TESTNET4),
        "signet" => Ok(&ChainParameters::SIGNET),
        "regtest" => Ok(&ChainParameters::REGTEST),
        other => Err(format!(
            "no network is called `{other}`: it is mainnet, testnet4, signet or regtest"
        )),
    }
}

pub fn now() -> Result<UnixTimeSeconds, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?;
    let seconds = i64::try_from(now.as_secs()).map_err(|error| error.to_string())?;
    Ok(UnixTimeSeconds::new(seconds))
}
