//! What a snapshot must be. A file proves nothing about itself: this comes from a node that you trust, or from what every node knows.

#![allow(dead_code, reason = "each recipe takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use bitcoin2050_primitives::BlockHash;
use bitcoin2050_snapshot::{
    Network, SnapshotAnchor, SnapshotMetadata, UtxoSetHash, VerifyError, pinned_anchor,
    pinned_anchors,
};
use serde_json::Value;

/// The start of the file, that says of which block it is.
pub const METADATA_BYTES: usize = 51;

/// Reads it. A disk or a line that fails says so itself: the file is not short for that.
pub fn read_start(mut file: impl Read) -> io::Result<[u8; METADATA_BYTES]> {
    let mut start = [0; METADATA_BYTES];
    file.read_exact(&mut start).map_err(|error| match error.kind() {
        ErrorKind::UnexpectedEof => {
            io::Error::new(error.kind(), "this is too short for a snapshot")
        }
        _ => error,
    })?;
    Ok(start)
}

/// What a node says when it writes a snapshot, with `dumptxoutset utxo.dat latest`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeAnswer {
    pub height: u32,
    pub block_hash: BlockHash,
    pub coins_hash: UtxoSetHash,
    pub coin_count: u64,
}

impl NodeAnswer {
    pub fn from_file(path: &Path) -> Result<Self, Box<dyn Error>> {
        let named = |error: Box<dyn Error>| format!("{}: {error}", path.display());
        let text = fs::read_to_string(path).map_err(|error| named(error.into()))?;
        Ok(Self::from_json(&text).map_err(named)?)
    }

    /// Reads what the command line of the node prints, or the same inside the answer of its HTTP interface.
    pub fn from_json(text: &str) -> Result<Self, Box<dyn Error>> {
        let json: Value =
            serde_json::from_str(text).map_err(|error| format!("this is not JSON: {error}"))?;
        let answer = json.get("result").unwrap_or(&json);
        let field = |name: &str| {
            let value = answer.get(name).ok_or_else(|| format!("the answer has no {name}"))?;
            Ok::<_, String>(value.as_str().map_or_else(|| value.to_string(), str::to_owned))
        };
        Ok(Self {
            height: field("base_height")?.parse()?,
            block_hash: field("base_hash")?.parse()?,
            coins_hash: field("txoutset_hash")?.parse()?,
            coin_count: field("coins_written")?.parse()?,
        })
    }
}

/// What the file that starts with `metadata` must be. Without an answer, only the few blocks that every node knows will do.
pub fn anchor_for(
    metadata: &SnapshotMetadata,
    answer: Option<&NodeAnswer>,
) -> Result<SnapshotAnchor, String> {
    let (network, block_hash) = (metadata.network, &metadata.base_block_hash);
    let Some(answer) = answer else {
        return pinned_anchor(network, block_hash).ok_or_else(|| {
            let known: Vec<String> = pinned_anchors(network)
                .iter()
                .map(|anchor| anchor.base_height().to_string())
                .collect();
            let network = name_of(network);
            format!(
                "it is of block {block_hash} of {network}, that not every node knows: give the answer of a node that you trust \
                 (without it: block {})",
                known.join(", ")
            )
        });
    };
    // Found at the first bytes, before anybody sends billions of false coins.
    if metadata.coin_count != answer.coin_count {
        let (announced, expected) = (metadata.coin_count, answer.coin_count);
        let coins = if announced == 1 { "coin" } else { "coins" };
        let are = if expected == 1 { "is" } else { "are" };
        return Err(format!("it announces {announced} {coins}, and {expected} {are} expected"));
    }
    let NodeAnswer { height, coins_hash, .. } = *answer;
    Ok(SnapshotAnchor::from_trusted_values(network, height, answer.block_hash, coins_hash))
}

/// The height of the block that the file names, which it gives by its hash alone. The answer of the node has it; for a few blocks, every node
/// knows it. `None` when nobody told us.
pub fn height_of(
    metadata: &SnapshotMetadata,
    answer: Option<&NodeAnswer>,
) -> Result<Option<u32>, String> {
    let block_hash = &metadata.base_block_hash;
    match answer {
        Some(answer) if answer.block_hash != *block_hash => Err(format!(
            "it is of block {block_hash}, and the answer is about block {}",
            answer.block_hash
        )),
        Some(answer) => Ok(Some(answer.height)),
        None => {
            let known = pinned_anchor(metadata.network, block_hash);
            Ok(known.map(|anchor| anchor.base_height()))
        }
    }
}

/// Why the file is refused, in the words of somebody who never read how it is made.
pub fn explained(refusal: &VerifyError) -> String {
    match refusal {
        VerifyError::HashMismatch { expected, computed } => {
            let start = |hash: &UtxoSetHash| hash.to_string().chars().take(8).collect::<String>();
            let (computed, expected) = (start(computed), start(expected));
            format!(
                "one coin at least is false: they add up to {computed}…, and not to {expected}…"
            )
        }
        VerifyError::BaseBlockMismatch { expected, found } => {
            format!("it is of block {found}, and not of block {expected}")
        }
        other => other.to_string(),
    }
}

pub fn name_of(network: Network) -> &'static str {
    match network {
        Network::Mainnet => "mainnet",
        Network::Testnet3 => "testnet3",
        Network::Testnet4 => "testnet4",
        Network::Signet => "signet",
        Network::Regtest => "regtest",
        Network::Own(_) => "a network of one's own",
    }
}
