//! The coins of a chain, kept on the disk beside a node. Each time, only the new blocks are checked, with every signature and every
//! rule. When another branch has won, it goes back by itself. Stopped at any moment, it goes on from there.

#![allow(dead_code, reason = "each program of this page takes what it needs")]

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use bitcoin2050_block_files::{
    BlockDirectory, BlockReader, FileEnd, IndexedBlock, NetworkMagic, SpentCoin, UndoErrorKind,
    UndoReader,
};
use bitcoin2050_consensus::{ChainParameters, HeaderCheckError};
use bitcoin2050_primitives::{BlockHash, BlockHeader, BlockIntegrity, ByteReader};
use bitcoin2050_utxo_store::{
    ApplyError, BlockChanges, BlockTag, Coin, CreationRule, EngineError, PageStore,
    PageStoreOptions, SpentCoins,
};
use bitcoin2050_validation::block_times::BlockTimes;
use bitcoin2050_validation::chain::{
    BatchLimits, BlockBatch, ChainError, ChainValidator, FeedError, InvalidBlock, OutOfPlace,
    PlaceFault, PlacedBatches, PlacedError, ValidatedBatchStore,
};
use bitcoin2050_validation::from_files::{
    BatchReader, BlockFilesError, ChainEnd, ChainPlan, plan_chain,
};
use bitcoin2050_validation::{
    ExecutionError, OrderedStore, PipelineOptions, ScriptVerifier, UndoRecord, UndoRetention,
};

use crate::branches::{
    Branches, best_without, is_judged_after_writing, is_last_block_lost, is_next_block_lost,
    node_went_on_after, those_after,
};

use crate::held_file;

/// What is validated, then written, at once: 32 MB of blocks, or a thousand of them.
const BATCH: BatchLimits = BatchLimits { target_bytes: 32 << 20, max_blocks: 1_000 };
const HEADER_BYTES: usize = 80;

type Failure = Box<dyn Error>;

pub struct Ledger {
    /// The files of the node. They are only read, and the node may be running.
    pub directory: BlockDirectory,
    pub parameters: &'static ChainParameters,
    pub verifier: ScriptVerifier,
    pub options: PipelineOptions,
    pub batch: BatchLimits,
    blocks: PathBuf,
    folder: PathBuf,
    /// Blocks that break a rule, and that the node refused too. It keeps them in its files.
    refused: HashSet<BlockHash>,
    valid_blocks: Vec<IndexedBlock>,
}

/// Where the ledger stands after a look at the files.
#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    /// Everything is valid up to this block.
    pub height: usize,
    pub coin_count: usize,
    pub new_blocks: usize,
    /// Blocks of a branch that lost since last time.
    pub taken_back: usize,
    /// Blocks of the files that nothing links to the chain: one before them is missing, or they are damaged.
    pub unlinked_blocks: usize,
    /// Those of them that came after the last block of the chain: a block is missing, or damaged, and they wait for it. The others are old
    /// blocks that lost, and the chain went on without them.
    pub waiting_blocks: usize,
    /// The height of the last block of the files, when the node took one after it that none of them has: their end is lost.
    pub cut_after: Option<usize>,
    /// The first block that was valid last time, and that the files no longer hold. The ledger did not move, and `height` is the block before.
    pub lost: Option<u32>,
    /// The file that is damaged and the place in it, when that is why `lost` is lost.
    pub damage: Option<String>,
    pub refusal: Option<Refusal>,
    /// After `stand_after`, the last blocks before the one that was asked for, when the node never took them. It wrote nowhere the coins that they spent: a
    /// ledger that went there would not come back, so it stops before them.
    pub never_taken: Vec<IndexedBlock>,
    /// The last block of the ledger before this look.
    began_at: BlockTag,
}

/// A block that breaks a rule.
#[derive(Debug, PartialEq, Eq)]
pub struct Refusal {
    pub height: u32,
    pub why: String,
    /// The node did not go on after it, and the rule is one that a node judges once the block is in its files: it refused it too.
    pub may_be_refused_by_the_node: bool,
}

impl Step {
    /// The ledger did not move: a block that was valid last time is no longer there.
    fn before_the_lost(lost: u32, coins: &PageStore) -> Result<Self, Failure> {
        Ok(Self {
            height: usize::try_from(lost)?.saturating_sub(1),
            coin_count: coins.coin_count(),
            new_blocks: 0,
            taken_back: 0,
            unlinked_blocks: 0,
            waiting_blocks: 0,
            cut_after: None,
            lost: Some(lost),
            damage: None,
            refusal: None,
            never_taken: Vec::new(),
            began_at: coins.last_commit().tag,
        })
    }

    /// What to say of `lost`, and of the damage behind it.
    pub fn lost_in_words(&self) -> Option<String> {
        let words = lost_in_words(self.lost?);
        Some(self.damage.iter().fold(words, |words, damage| format!("{words}: {damage}")))
    }
}

impl Ledger {
    /// `folder` is its own, a new one the first time.
    pub fn open(
        blocks: &Path,
        (magic, parameters): (NetworkMagic, &'static ChainParameters),
        folder: &Path,
    ) -> Result<Self, Failure> {
        let directory = BlockDirectory::open(blocks, magic)?;
        if directory.file_numbers().is_empty() {
            return Err(format!("{} has no blk*.dat file", blocks.display()).into());
        }
        fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        let threads = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
        Ok(Self {
            directory,
            parameters,
            verifier: ScriptVerifier::new(),
            options: PipelineOptions::with_threads(threads),
            batch: BATCH,
            blocks: blocks.to_path_buf(),
            folder: folder.to_path_buf(),
            refused: HashSet::new(),
            valid_blocks: Vec::new(),
        })
    }

    /// Checks the blocks that came since last time, but for the last `blocks_left` ones. `progress` is told the height each time that
    /// what is valid is on the disk for good.
    pub fn catch_up(
        &mut self,
        blocks_left: usize,
        progress: &mut dyn FnMut(u32) -> io::Result<()>,
    ) -> Result<Step, Failure> {
        // The files may be new ones: a node starts one every few hundred blocks.
        self.directory = BlockDirectory::open(&self.blocks, self.directory.magic())?;
        let first = self.parameters.genesis_block_hash();
        let threads = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
        let plan = match plan_chain(&self.directory, first, ChainEnd::MostWork, threads) {
            Ok(plan) => plan,
            Err(error) => return self.lost_by_damage(error.to_string()),
        };
        self.forget_the_refused_that_the_node_took(&plan);

        let (mut first_place, mut refusal) = (None, None);
        loop {
            let Branches { mut chain, others } = best_without(&self.refused, &plan);
            let wanted = chain.len().saturating_sub(blocks_left).max(1);
            let mut step = self.follow(&chain, wanted, &others, progress)?;
            let began_at = *first_place.get_or_insert(step.began_at);
            if let Some(found) = step.refusal.take_if(|found| found.may_be_refused_by_the_node) {
                // The node is on the best of the other branches: so are we, after another turn.
                self.refused.insert(chain[usize::try_from(found.height)?].block_hash);
                refusal = Some(found);
                continue;
            }
            step.unlinked_blocks = plan.unlinked_block_count();
            step.waiting_blocks = waiting_blocks(&chain, &others);
            step.cut_after = self.cut_after(&chain)?;
            if began_at != step.began_at && step.lost.is_none() {
                // Several turns went forward, and perhaps back: what counts is where they began, and where they end.
                step.taken_back = blocks_to_take_back(began_at, &chain, &others).unwrap_or(0);
                let shared = usize::try_from(began_at.height)?.saturating_sub(step.taken_back);
                step.new_blocks = step.height.saturating_sub(shared);
            }
            step.refusal = step.refusal.or(refusal);
            chain.truncate(step.height + 1);
            self.valid_blocks = chain;
            return Ok(step);
        }
    }

    /// A damaged file tells a byte, and no block. The first block that was valid last time, and that nobody can read in the files any more, says more.
    fn lost_by_damage(&self, damage: String) -> Result<Step, Failure> {
        let scans = self.directory.scan_all_files();
        let blocks = scans.iter().flat_map(|file| &file.scan.blocks);
        let names: HashSet<BlockHash> = blocks.map(|block| block.block_hash).collect();
        let last_time = self.kept_headers()?;
        let lost = last_time.iter().position(|header| !names.contains(&header.block_hash()));
        let Some(lost) = lost else { return Err(damage.into()) };
        let step = Step::before_the_lost(u32::try_from(lost)?, &self.open_coins()?)?;
        Ok(Step { damage: Some(damage), ..step })
    }

    /// The height of the last block of `chain`, when a block after it is lost.
    fn cut_after(&self, chain: &[IndexedBlock]) -> Result<Option<usize>, String> {
        let Some(last) = chain.last() else { return Ok(None) };
        let magic = self.directory.magic();
        let is_cut = is_next_block_lost(&last.block_hash, &self.blocks, magic)?
            || is_last_block_lost(&self.blocks, magic)?;
        Ok(is_cut.then_some(chain.len() - 1))
    }

    /// A node with a fault may take a block some time after it wrote it. It is judged again, and this time it is an alarm.
    fn forget_the_refused_that_the_node_took(&mut self, plan: &ChainPlan) {
        if !self.refused.is_empty() {
            let blocks = [plan.chain_blocks(), plan.off_chain_blocks()].concat();
            let directory = &self.directory;
            self.refused.retain(|name| !node_went_on_after(name, directory, &blocks));
        }
    }

    /// Of the last valid block.
    pub fn height(&self) -> usize {
        self.valid_blocks.len().saturating_sub(1)
    }

    /// The chain up to the last valid block, where each one is in the files of the node. Empty before `catch_up`.
    pub fn valid_blocks(&self) -> &[IndexedBlock] {
        &self.valid_blocks
    }

    /// Goes to the block of that name, forward or back, on the chain of the node or on a branch. Nothing when the files do not hold it.
    /// It stops before the blocks that the node never took, and gives them in `never_taken`.
    pub fn stand_after(&self, block_hash: &BlockHash) -> Result<Option<Step>, Failure> {
        let mut blocks = Vec::new();
        for file in self.directory.scan_all_files() {
            if let FileEnd::Damaged(error) = file.scan.end {
                return Err(format!("damaged file: {error}").into());
            }
            blocks.extend(file.scan.blocks);
        }
        let by_name: HashMap<BlockHash, IndexedBlock> =
            blocks.iter().map(|block| (block.block_hash, *block)).collect();
        if !by_name.contains_key(block_hash) {
            return Ok(None);
        }
        let mut branch = Vec::new();
        let mut name = *block_hash;
        while name != self.parameters.genesis_block_hash() {
            let block = by_name.get(&name).filter(|_| branch.len() < blocks.len());
            let block = block.ok_or_else(|| format!("block {name}, before it, is missing"))?;
            branch.push(*block);
            name = block.previous_block_hash;
        }
        branch.push(*by_name.get(&name).ok_or("the first block of the network is missing")?);
        branch.reverse();
        let never_taken = branch.split_off(self.count_to_stand_on(&branch)?);
        let step = self.follow(&branch, branch.len(), &blocks, &mut |_| Ok(()))?;
        match step.lost_in_words() {
            Some(words) => Err(words.into()),
            None => Ok(Some(Step { never_taken, ..step })),
        }
    }

    /// How many blocks of `branch` the ledger can go through and come back from: all of them, but the last ones when the node never took them.
    fn count_to_stand_on(&self, branch: &[IndexedBlock]) -> Result<usize, Failure> {
        let stands = self.open_coins()?.last_commit().tag;
        let mut records = UndoReader::new(&self.directory);
        let mut count = branch.len();
        for (height, block) in branch.iter().enumerate().skip(1).rev() {
            if BlockTag::of_block(u32::try_from(height)?, &block.block_hash) == stands {
                break;
            }
            let read = records.read_undo(block);
            if !read.is_err_and(|error| matches!(error.kind, UndoErrorKind::NoRecord)) {
                break;
            }
            count = height;
        }
        Ok(count)
    }

    /// The bytes of these blocks, as the files of the node hold them.
    pub fn bytes_of(&self, blocks: &[IndexedBlock]) -> Result<Vec<Vec<u8>>, Failure> {
        let mut reader = BlockReader::new(&self.directory);
        let mut bytes = Vec::with_capacity(blocks.len());
        for block in blocks {
            bytes.push(reader.read_block(block)?.bytes.to_vec());
        }
        Ok(bytes)
    }

    /// The blocks that break a rule, that the node refused too, and that are left out since then.
    pub fn refused(&self) -> &HashSet<BlockHash> {
        &self.refused
    }

    /// The coins, and the headers from the first block to the one where the ledger stands.
    pub fn coins_and_headers(&self) -> Result<(PageStore, Vec<BlockHeader>), Failure> {
        Ok((self.open_coins()?, self.kept_headers()?))
    }

    /// Goes back to the last block that both have, then forward along the `wanted` first blocks of `chain`.
    fn follow(
        &self,
        chain: &[IndexedBlock],
        wanted: usize,
        others: &[IndexedBlock],
        progress: &mut dyn FnMut(u32) -> io::Result<()>,
    ) -> Result<Step, Failure> {
        let mut coins = self.open_coins()?;
        let began_at = coins.last_commit().tag;
        if let Err(lost) = blocks_to_take_back(began_at, chain, others) {
            let damage = self.damage_in_the_place_of(lost, chain, others);
            return Ok(Step { damage, ..Step::before_the_lost(lost, &coins)? });
        }
        let taken_back = self.go_back(&mut coins, chain, others)?;
        let height = usize::try_from(coins.last_commit().tag.height)?;
        let new_blocks = &chain[height + 1..wanted.max(height + 1)];
        let mut headers = self.headers_of(&chain[..=height])?;

        // Blocks missing after this are the affair of `catch_up`, which sees all the files.
        let mut step = Step {
            height,
            coin_count: coins.coin_count(),
            new_blocks: new_blocks.len(),
            taken_back,
            unlinked_blocks: 0,
            waiting_blocks: 0,
            cut_after: None,
            lost: None,
            damage: None,
            refusal: None,
            never_taken: Vec::new(),
            began_at,
        };
        if !new_blocks.is_empty() {
            match self.validate(coins, &headers, new_blocks, progress)? {
                Ok(coin_count) => {
                    step.height += new_blocks.len();
                    step.coin_count = coin_count;
                }
                Err(refused) => {
                    // The valid blocks before it are kept.
                    let coins = self.open_coins()?;
                    step.height = usize::try_from(coins.last_commit().tag.height)?;
                    step.coin_count = coins.coin_count();
                    step.new_blocks = step.height.saturating_sub(height);
                    let name = &chain[usize::try_from(refused.height)?].block_hash;
                    let blocks = [chain, others].concat();
                    let may_be_refused_by_the_node = refused.is_judged_after_writing
                        && !node_went_on_after(name, &self.directory, &blocks);
                    let Refused { height, why, .. } = refused;
                    step.refusal = Some(Refusal { height, why, may_be_refused_by_the_node });
                }
            }
        }
        headers.extend(self.read_headers(&chain[height + 1..=step.height.max(height)])?);
        self.write_headers(&headers)?;
        Ok(step)
    }

    /// Every rule and every signature, on all the threads. Gives the number of coins, or the block that breaks a rule.
    fn validate(
        &self,
        coins: PageStore,
        headers: &[BlockHeader],
        new_blocks: &[IndexedBlock],
        progress: &mut dyn FnMut(u32) -> io::Result<()>,
    ) -> Result<Result<usize, Refused>, Failure> {
        let next_height = u32::try_from(headers.len())?;
        let times = BlockTimes::new(0, headers.iter().map(|header| header.time).collect());
        let (first, later) = headers.split_first().ok_or("the first header is missing")?;
        let source = BatchReader::new(&self.directory, new_blocks, next_height, self.batch);
        // Checks what depends on the headers before: the order, the difficulty, the times, the lock times.
        let placed = PlacedBatches::after(first, later, source, self.parameters);
        let network = self.parameters.network();
        let mut validator = ChainValidator::resuming(
            OrderedStore(coins),
            times,
            network,
            &self.verifier,
            self.options,
        );
        let mut on_the_disk = OnTheDisk { height: 0, progress };
        let fed =
            validator.validate_every_batch_into(placed, &mut on_the_disk, UndoRetention::Discard);
        match fed {
            Ok(_) => {
                let mut coins = validator.finish()?.set.0;
                coins.flush().map_err(|error| once_put_right(&error))?;
                Ok(Ok(coins.coin_count()))
            }
            Err(FeedError::Validation(ChainError::InvalidBlock(invalid))) => {
                Ok(Err(Refused::by_itself(&invalid)))
            }
            Err(FeedError::Source(PlacedError::OutOfPlace(out_of_place))) => {
                Ok(Err(Refused::for_its_place(&out_of_place)))
            }
            Err(other) => Err(fault_in_words(&other).into()),
        }
    }

    /// Takes back the blocks of a branch that lost. The coins that they had spent are in the files `rev*.dat` of the node.
    fn go_back(
        &self,
        coins: &mut PageStore,
        chain: &[IndexedBlock],
        others: &[IndexedBlock],
    ) -> Result<usize, Failure> {
        let mut taken_back = 0;
        loop {
            let last = coins.last_commit().tag;
            let is_last =
                |block: &&IndexedBlock| BlockTag::of_block(last.height, &block.block_hash) == last;
            if chain.get(usize::try_from(last.height)?).as_ref().is_some_and(is_last) {
                break;
            }
            let block = chain.iter().chain(others).find(is_last);
            let block = block.ok_or_else(|| lost_in_words(last.height))?;
            self.undo(coins, block, last.height)?;
            taken_back += 1;
        }
        coins.flush()?;
        Ok(taken_back)
    }

    fn undo(
        &self,
        coins: &mut PageStore,
        block: &IndexedBlock,
        height: u32,
    ) -> Result<(), Failure> {
        let mut blocks = BlockReader::new(&self.directory);
        let decoded = blocks.read_block(block)?.decode()?;
        let changes = BlockChanges::of_block(&decoded, height, CreationRule::MustBeNew)?;
        let spends = changes.transactions.iter().skip(1).flat_map(|each| &each.spent);
        let mut spent = Vec::new();
        let mut records = UndoReader::new(&self.directory);
        let came_back = records.read_undo(block)?.decode()?.into_iter().flatten();
        for (outpoint, coin) in spends.zip(came_back) {
            let SpentCoin { height, is_coinbase, amount_sats, script_pubkey, .. } = coin;
            let script_pubkey = script_pubkey.into();
            spent.push((*outpoint, Coin { height, is_coinbase, amount_sats, script_pubkey }));
        }
        let spent = SpentCoins { spent, replaced: Vec::new() };
        let last = BlockTag::of_block(height, &block.block_hash);
        let before = BlockTag::of_block(height - 1, &block.previous_block_hash);
        coins.undo_block_at(&changes, &spent, last, before)?;
        Ok(())
    }

    /// Where a block stands that follows the last good one, and that is not what its header says: it is the lost one, with a header that the disk has
    /// changed, and so another name.
    fn damage_in_the_place_of(
        &self,
        lost: u32,
        chain: &[IndexedBlock],
        others: &[IndexedBlock],
    ) -> Option<String> {
        let height = usize::try_from(lost).ok()?;
        let before = chain.get(height.checked_sub(1)?)?.block_hash;
        let mut reader = BlockReader::new(&self.directory);
        let mut is_changed = |block: &&IndexedBlock| {
            let read = reader.read_block(block).and_then(|bytes| bytes.decode());
            !read.is_ok_and(|read| self.is_whole(height, read.integrity()))
        };
        let mut following =
            chain.iter().chain(others).filter(|block| block.previous_block_hash == before);
        following.find(&mut is_changed).map(not_its_header)
    }

    /// Whether the transactions and the signatures of a block are those of its header: on a damaged disk, they are not.
    pub fn is_whole(&self, height: usize, integrity: BlockIntegrity) -> bool {
        let segwit_height = self.parameters.consensus().segwit_height().value();
        match integrity {
            BlockIntegrity::Whole => true,
            // A few miners wrote such blocks before the rule began, and they are right.
            BlockIntegrity::WithoutItsWitnesses => {
                u32::try_from(height).is_ok_and(|height| height < segwit_height)
            }
            _ => false,
        }
    }

    fn open_coins(&self) -> Result<PageStore, Failure> {
        let first = BlockTag::of_block(0, &self.parameters.genesis_block_hash());
        let folder = self.folder.join("coins");
        match PageStore::open_or_create(&folder, first, PageStoreOptions::default()) {
            Ok((coins, _)) => Ok(coins),
            Err(EngineError::DirectoryLocked { .. }) => {
                Err(format!("{}: another program is at work there", folder.display()).into())
            }
            Err(error)
                if error.is_damage() || matches!(error, EngineError::DirectoryNotEmpty { .. }) =>
            {
                let folder = self.folder.display();
                Err(format!(
                    "{error}. Remove the folder {folder}, and start again from the first block"
                )
                .into())
            }
            Err(error) => Err(once_put_right(&error).into()),
        }
    }

    fn headers_file(&self) -> PathBuf {
        self.folder.join("headers")
    }

    /// The headers of `blocks`, the first of the chain and those after it: from our file, and from the blocks for those that it
    /// lacks, or that are not the right ones.
    fn headers_of(&self, blocks: &[IndexedBlock]) -> Result<Vec<BlockHeader>, Failure> {
        let mut headers = self.kept_headers()?;
        let pairs = headers.iter().zip(blocks);
        let right = pairs.take_while(|(header, block)| header.block_hash() == block.block_hash);
        let right_count = right.count();
        headers.truncate(right_count);
        headers.extend(self.read_headers(&blocks[right_count..])?);
        Ok(headers)
    }

    /// Those of our file, from the first block of the chain to the last one that was valid last time. None the first time.
    fn kept_headers(&self) -> Result<Vec<BlockHeader>, Failure> {
        let kept = match fs::read(self.headers_file()) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            kept => kept.map_err(|error| format!("{}: {error}", self.headers_file().display()))?,
        };
        let (whole, _piece) = kept.as_chunks::<HEADER_BYTES>();
        let headers = whole.iter().map(|bytes| BlockHeader::decode_exact(bytes));
        Ok(headers.collect::<Result<_, _>>()?)
    }

    fn read_headers(&self, blocks: &[IndexedBlock]) -> Result<Vec<BlockHeader>, Failure> {
        let mut reader = BlockReader::new(&self.directory);
        let mut headers = Vec::with_capacity(blocks.len());
        for block in blocks {
            let bytes = reader.read_block(block)?.bytes;
            headers.push(BlockHeader::decode(&mut ByteReader::new(bytes))?);
        }
        Ok(headers)
    }

    /// Read again in the files of the node, each header would cost a whole block.
    fn write_headers(&self, headers: &[BlockHeader]) -> io::Result<()> {
        let bytes: Vec<u8> = headers.iter().flat_map(BlockHeader::encode).collect();
        write_whole(&self.headers_file(), &bytes)
    }
}

/// Writes a file under another name, then gives it its own: whoever reads it has the old one or the new one. What is there under the other name is
/// removed, and never opened: a link that somebody put there leads to a file that is not ours.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut unfinished = path.as_os_str().to_owned();
    unfinished.push(".unfinished");
    let removed = match fs::remove_file(&unfinished) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    };
    removed
        .and_then(|()| File::create_new(&unfinished)?.write_all(bytes))
        .and_then(|()| held_file::rename(&unfinished, path))
        .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))
}

/// How many blocks separate the place where the ledger stands from `chain`. The error is the first of them, by its height, that is no longer
/// in the files.
fn blocks_to_take_back(
    stands: BlockTag,
    chain: &[IndexedBlock],
    others: &[IndexedBlock],
) -> Result<usize, u32> {
    let is_on_chain = |tag: BlockTag| {
        let block = usize::try_from(tag.height).ok().and_then(|height| chain.get(height));
        block.is_some_and(|block| BlockTag::of_block(tag.height, &block.block_hash) == tag)
    };
    if is_on_chain(stands) {
        return Ok(0);
    }
    let all = chain.iter().chain(others);
    let previous: HashMap<[u8; 32], BlockHash> = all
        .map(|block| (*block.block_hash.as_hash().as_bytes(), block.previous_block_hash))
        .collect();
    let (mut tag, mut count) = (stands, 0);
    while !is_on_chain(tag) {
        let before = previous.get(&tag.block_hash).zip(tag.height.checked_sub(1));
        let Some((name, height)) = before else {
            // When the files end sooner, the first one that they lack is the one after their last.
            return Err(u32::try_from(chain.len()).map_or(tag.height, |next| next.min(tag.height)));
        };
        tag = BlockTag::of_block(height, name);
        count += 1;
    }
    Ok(count)
}

/// How many blocks nothing links to the chain, of those that were written after its last one.
fn waiting_blocks(chain: &[IndexedBlock], others: &[IndexedBlock]) -> usize {
    let Some(last) = chain.last() else { return 0 };
    let names = chain.iter().map(|block| block.block_hash).collect();
    let (_, unlinked) = those_after(names, others);
    unlinked.iter().filter(|block| block.location > last.location).count()
}

/// What to say when no block is to blame.
pub fn fault_in_words(fault: &FeedError<PlacedError<BlockFilesError>, Failure>) -> String {
    match fault {
        FeedError::Validation(ChainError::Execution(ExecutionError::Store {
            error: ApplyError::Storage { description },
            ..
        })) => once_put_right(description),
        other => other.to_string(),
    }
}

/// What to say when the disk is full, or when the folder belongs to another account.
fn once_put_right(error: &dyn fmt::Display) -> String {
    format!("{error}. The coins are safe: once that is put right, it goes on")
}

/// What to say of a block whose transactions are not those that its header names.
pub fn not_its_header(block: &IndexedBlock) -> String {
    // Where its record starts: the crate gives this place too, for the damages that it finds itself.
    let (file, byte) = (block.location.file_number, block.location.record_offset_bytes);
    format!("it is not what its header says, {file} at byte {byte}")
}

fn lost_in_words(height: u32) -> String {
    format!("block {height} is missing or damaged, and it was valid last time")
}

/// The name that nodes give to the rule, and a sentence.
pub struct Refused {
    pub height: u32,
    pub why: String,
    /// A block that breaks the other rules is never written by a node.
    pub is_judged_after_writing: bool,
}

impl Refused {
    pub fn by_itself(invalid: &InvalidBlock) -> Self {
        let error = &invalid.error;
        Self {
            height: invalid.height,
            // Bytes that are not a block break no rule that has a name: the sentence says it.
            why: error.reject_reason().map_or(error.to_string(), |name| format!("{name}: {error}")),
            is_judged_after_writing: is_judged_after_writing(&invalid.error),
        }
    }

    /// What depends on the blocks before it: its difficulty, its time, its height, its lock times.
    pub fn for_its_place(out_of_place: &OutOfPlace) -> Self {
        let words = match &out_of_place.fault {
            PlaceFault::Header(HeaderCheckError::Invalid(rule)) => rule.explanation(),
            other => other.to_string(),
        };
        let name = out_of_place.reject_reason().unwrap_or_default();
        Self {
            height: out_of_place.height,
            why: format!("{name}: {words}"),
            is_judged_after_writing: false,
        }
    }
}

/// Writes the coins after each batch: a power cut costs one batch, and never the whole.
struct OnTheDisk<'progress> {
    height: u32,
    progress: &'progress mut dyn FnMut(u32) -> io::Result<()>,
}

impl ValidatedBatchStore<OrderedStore<PageStore>> for OnTheDisk<'_> {
    type Error = Failure;

    fn store_validated_batch(
        &mut self,
        batch: BlockBatch,
        _undo_records: Vec<UndoRecord>,
    ) -> Result<(), Self::Error> {
        self.height = batch.first_height() + u32::try_from(batch.len())? - 1;
        Ok(())
    }

    fn after_batch_stored(
        &mut self,
        coins: &mut OrderedStore<PageStore>,
    ) -> Result<(), Self::Error> {
        coins.0.flush().map_err(|error| once_put_right(&error))?;
        Ok((self.progress)(self.height)?)
    }
}
