//! A node for the tests: a folder of block files that receives blocks, and a folder of our own. Both go at the end.

#![allow(dead_code, reason = "each test takes what it needs")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use bitcoin2050_block_files::{BlockDirectory, NetworkMagic, NodeChain, encode_undo_record};
use bitcoin2050_consensus::{BlockHeight, ChainParameters, check_proof_of_work, height_push};
use bitcoin2050_primitives::{Block, Transaction, TransactionEncoding, compute_merkle_root, hex};

pub struct SampleNode(PathBuf);

impl SampleNode {
    pub fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder =
            std::env::temp_dir().join(format!("sample-node-{}-{number}", std::process::id()));
        fs::create_dir_all(folder.join("blocks")).unwrap();
        Self(folder)
    }

    /// A node with the files of the sample, key and coins spent included.
    pub fn of_the_sample() -> Self {
        let node = Self::new();
        for file in ["blk00000.dat", "rev00000.dat", "xor.dat"] {
            fs::copy(sample_folder().join(file), node.blocks().join(file)).unwrap();
        }
        node
    }

    pub fn blocks(&self) -> PathBuf {
        self.0.join("blocks")
    }

    pub fn own(&self) -> PathBuf {
        self.0.join("own")
    }

    pub fn inside(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Writes the file of the node: before each block, the mark of the network and its size.
    pub fn receive(&self, blocks: &[Vec<u8>]) {
        let mut file = Vec::new();
        for block in blocks {
            file.extend([0xfa, 0xbf, 0xb5, 0xda]);
            file.extend((block.len() as u32).to_le_bytes());
            file.extend(block);
        }
        fs::write(self.blocks().join("blk00000.dat"), file).unwrap();
    }

    /// One more block comes, and the node writes it after the last one. It writes nothing in its files `rev*.dat`: it did not take it.
    pub fn receive_one_more(&self, block: &[u8]) {
        let directory = BlockDirectory::open(&self.blocks(), NetworkMagic::REGTEST).unwrap();
        let scans = directory.scan_all_files();
        let last = scans.iter().flat_map(|file| &file.scan.blocks).last().unwrap().location;
        let end = last.block_offset_bytes() + u64::from(last.block_size_bytes);
        let size = u32::try_from(block.len()).unwrap().to_le_bytes();
        let mut record = [&[0xfa, 0xbf, 0xb5, 0xda], &size[..], block].concat();
        directory.key().apply(&mut record, end);
        let file = self.blocks().join("blk00000.dat");
        let mut bytes = fs::read(&file).unwrap();
        bytes.truncate(usize::try_from(end).unwrap());
        fs::write(&file, [bytes, record].concat()).unwrap();
    }

    /// The copy of this node stopped just after the block at this height. Its files `rev*.dat` are whole.
    pub fn cut_after(&self, height: u32) {
        let chain = NodeChain::open(&sample_folder(), NetworkMagic::REGTEST).unwrap();
        let last = chain.block_at(height).unwrap().location;
        self.cut_at(last.block_offset_bytes() + u64::from(last.block_size_bytes));
    }

    /// The same, at this byte of the file of blocks.
    pub fn cut_at(&self, end: u64) {
        let file = self.blocks().join("blk00000.dat");
        fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(end).unwrap();
        make_older(&file);
    }

    /// The disk changes one bit of the file of blocks.
    pub fn change_bit(&self, place: u64, bit: u8) {
        let file = self.blocks().join("blk00000.dat");
        let mut bytes = fs::read(&file).unwrap();
        bytes[usize::try_from(place).unwrap()] ^= 1 << bit;
        fs::write(&file, bytes).unwrap();
        make_older(&file);
    }

    /// Writes the records of the blocks that spend nothing but their own coinbase, as a node does: a list without a coin.
    pub fn receive_records_without_coins(&self, blocks: &[Vec<u8>]) {
        let mut file = Vec::new();
        for block in blocks {
            let previous = Block::decode_exact(block).unwrap().header.previous_block_hash;
            file.extend(encode_undo_record(NetworkMagic::REGTEST, &previous, &[0]).unwrap());
        }
        fs::write(self.blocks().join("rev00000.dat"), file).unwrap();
    }
}

impl Drop for SampleNode {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A file of an hour ago: what is wrong in one that was just written is waited for, half a second, as a node may be writing it.
fn make_older(file: &Path) {
    let an_hour_ago = SystemTime::now() - Duration::from_secs(60 * 60);
    fs::OpenOptions::new().write(true).open(file).unwrap().set_modified(an_hour_ago).unwrap();
}

pub fn sample_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks")
}

/// The 123 blocks of the sample, in the order of the chain.
pub fn blocks() -> Vec<Vec<u8>> {
    let lines = include_str!("../../sample/blocks.hex").lines();
    lines.map(|line| hex::decode(line).unwrap()).collect()
}

/// The block 115 that lost: the node of the sample followed another one.
pub fn lost_block() -> Vec<u8> {
    let chain = NodeChain::open(&sample_folder(), NetworkMagic::REGTEST).unwrap();
    let mut reader = chain.reader();
    reader.read_block(&chain.stale_blocks()[0]).unwrap().bytes.to_vec()
}

/// Where the record of each block of the sample begins, the one that lost included: the mark of the network, then a size.
pub fn record_places() -> Vec<u64> {
    let chain = NodeChain::open(&sample_folder(), NetworkMagic::REGTEST).unwrap();
    let blocks = chain.blocks().map(|(_, block)| block).chain(chain.stale_blocks());
    let mut places: Vec<u64> = blocks.map(|block| block.location.record_offset_bytes).collect();
    places.sort_unstable();
    places
}

/// A block, changed, with a Merkle root and a proof of work that are right again.
pub fn mined_again(block: &[u8], change: impl FnOnce(&mut Block)) -> Vec<u8> {
    let mut changed = Block::decode_exact(block).unwrap();
    change(&mut changed);
    let txids: Vec<_> = changed.transactions.iter().map(Transaction::txid).collect();
    changed.header.merkle_root = compute_merkle_root(&txids).root();
    while check_proof_of_work(&changed.header, ChainParameters::REGTEST.consensus()).is_err() {
        changed.header.nonce += 1;
    }
    changed.encode(TransactionEncoding::WithWitness)
}

/// One satoshi more than its miner may take: a node refuses it, and keeps it in its files.
pub fn too_rich(block: &[u8]) -> Vec<u8> {
    mined_again(block, |block| block.transactions[0].outputs[0].value.0 += 1)
}

/// A block without a payment that follows `parent`, at `height`: `mark` makes one different from another.
pub fn empty_block_after(parent: &[u8], height: u32, mark: u8) -> Vec<u8> {
    mined_again(parent, |block| {
        block.header.previous_block_hash = block.header.block_hash();
        block.header.time += 1;
        block.transactions.truncate(1);
        let coinbase = &mut block.transactions[0];
        write_height(coinbase, height, mark);
        coinbase.inputs[0].witness.edit(Vec::clear);
        coinbase.outputs.truncate(1);
        coinbase.outputs[0].value.0 = 5_000_000_000;
    })
}

/// Two branches after the same block: a good one, and another whose first block is bad. The node took the good one, then received the two
/// others, and refused them.
pub struct Refused {
    /// Up to the last good block, whose height is 101.
    pub taken: Vec<Vec<u8>>,
    pub bad: Vec<u8>,
    pub after_the_bad_one: Vec<u8>,
}

impl Refused {
    pub fn branch_of_two() -> Self {
        let mut taken = blocks()[..=100].to_vec();
        taken.push(empty_block_after(&taken[100], 101, 1));
        let bad = too_rich(&empty_block_after(&taken[100], 101, 2));
        let after_the_bad_one = empty_block_after(&bad, 102, 2);
        Self { taken, bad, after_the_bad_one }
    }

    /// Every block, in the order in which it came.
    pub fn blocks(&self) -> Vec<Vec<u8>> {
        [self.taken.clone(), vec![self.bad.clone(), self.after_the_bad_one.clone()]].concat()
    }
}

/// Writes another height at the start of the coinbase.
pub fn write_height(coinbase: &mut Transaction, height: u32, mark: u8) {
    let mut script = height_push(BlockHeight::new(height));
    script.extend([0, mark]);
    coinbase.inputs[0].script_sig = script;
}
