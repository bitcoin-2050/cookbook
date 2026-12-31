//! A whole chain in memory: its blocks, and the coins that nobody spent.

#![allow(dead_code, reason = "each recipe takes what it needs")]

use std::collections::HashMap;

use bitcoin2050_block_template::{ChainTip, Coin, TemplateChain};
use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, ChainParameters, HeaderAncestry, NetworkParameters,
};
use bitcoin2050_primitives::constants::MAX_SCRIPT_SIZE_BYTES;
use bitcoin2050_primitives::{Block, BlockHash, OutPoint};

/// The network of the tests, where one nonce out of two is good.
const NETWORK: &ChainParameters = &ChainParameters::REGTEST;
/// The time and the difficulty of its first block.
pub const FIRST_HEADER: AncestorHeader = AncestorHeader { time: 1_296_688_602, bits: 0x207f_ffff };

const OP_RETURN: u8 = 0x6a;

pub struct MemoryChain {
    blocks: Vec<KnownBlock>,
    coins: HashMap<OutPoint, Coin>,
}

pub struct KnownBlock {
    pub hash: BlockHash,
    pub version: i32,
    pub header: AncestorHeader,
    /// All but the first one, which every chain of this network starts with.
    pub block: Option<Block>,
}

impl MemoryChain {
    /// The first block alone. Its coin can never be spent.
    pub fn new() -> Self {
        let hash = NETWORK.genesis_block_hash();
        let first = KnownBlock { hash, version: 1, header: FIRST_HEADER, block: None };
        Self { blocks: vec![first], coins: HashMap::new() }
    }

    pub fn at(&self, height: u32) -> Option<&KnownBlock> {
        self.blocks.get(usize::try_from(height).ok()?)
    }

    pub fn blocks(&self) -> &[KnownBlock] {
        &self.blocks
    }

    /// The blocks that were mined: all but the first one.
    pub fn into_blocks(self) -> Vec<Block> {
        self.blocks.into_iter().filter_map(|known| known.block).collect()
    }

    pub fn coin_count(&self) -> usize {
        self.coins.len()
    }

    /// Takes a valid block mined on the last one: the coins that it spends go, those that it makes come, and it is the last one.
    pub fn take(&mut self, block: Block) {
        let height = self.tip().height + 1;
        for (position, transaction) in block.transactions.iter().enumerate() {
            for input in &transaction.inputs {
                self.coins.remove(&input.previous_output);
            }
            let txid = transaction.txid();
            for (output_index, output) in (0..).zip(&transaction.outputs) {
                if can_never_be_spent(&output.script_pubkey) {
                    continue;
                }
                let coin = Coin {
                    height,
                    is_coinbase: position == 0,
                    amount_sats: output.value.0.cast_unsigned(), // the block is valid: never below 0
                    script_pubkey: output.script_pubkey.clone(),
                };
                self.coins.insert(OutPoint { txid, output_index }, coin);
            }
        }
        self.blocks.push(KnownBlock {
            hash: block.block_hash(),
            version: block.header.version,
            header: AncestorHeader::from(&block.header),
            block: Some(block),
        });
    }
}

/// No node keeps such an output among the coins.
fn can_never_be_spent(script: &[u8]) -> bool {
    script.first() == Some(&OP_RETURN) || script.len() > MAX_SCRIPT_SIZE_BYTES
}

impl HeaderAncestry for MemoryChain {
    fn header_at(&self, height: BlockHeight) -> Option<AncestorHeader> {
        self.at(height.value()).map(|block| block.header)
    }
}

/// What the next block needs to know of those before it.
impl TemplateChain for MemoryChain {
    fn network(&self) -> &'static NetworkParameters {
        NETWORK.consensus()
    }

    fn tip(&self) -> ChainTip {
        let height = u32::try_from(self.blocks.len()).unwrap_or(u32::MAX).saturating_sub(1);
        let block_hash = self.blocks.last().map_or_else(BlockHash::default, |block| block.hash);
        ChainTip { height, block_hash }
    }

    fn version_at(&self, height: BlockHeight) -> Option<i32> {
        self.at(height.value()).map(|block| block.version)
    }

    fn unspent_coin(&self, outpoint: &OutPoint) -> Option<Coin> {
        self.coins.get(outpoint).cloned()
    }
}
