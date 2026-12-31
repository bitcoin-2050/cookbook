//! Every branch that somebody sent, and the one to follow.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cell::Cell;
use std::collections::HashMap;

use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, ChainParameters, ContextError, HeaderAncestry, HeaderCheckError,
    HeaderContext, U256, UnixTimeSeconds, check_header,
};
use bitcoin2050_primitives::{BlockHash, BlockHeader, ChainWork};

/// A week of blocks. The first ones of the chain were easy: a false branch that leaves the chain long ago costs nearly nothing to make,
/// and thousands of them would fill the memory. One that leaves it this week needs the machines of a real miner.
const LONGEST_WAY_BACK: u32 = 1_008;

/// What to do with a header, and with who sent it.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    AlreadyKnown,
    /// On the branch to follow, or on one that has less work.
    Accepted,
    /// Its branch now has the most work: the blocks after that height are no longer the same.
    NewChain {
        undo_after: u32,
    },
    /// It leaves the chain too long ago to win: it is not kept.
    TooFarBehind,
    /// The headers before this one are not here: ask for them.
    AskForItsParent,
    /// It may be good later: nobody is to blame.
    AskAgainLater,
    /// It breaks a rule, said in words: do not listen to who sent it any more.
    Refused(String),
}

/// A header that passed, and its place.
#[derive(Clone, Copy)]
struct Known {
    header: AncestorHeader,
    parent: BlockHash,
    height: u32,
    work: ChainWork,
}

pub struct HeaderStore {
    network: &'static ChainParameters,
    known: HashMap<BlockHash, Known>,
    /// The last block of the chain to follow, once somebody sent the first one.
    best: Option<BlockHash>,
}

/// The branch that ends at a block. Two branches have a header at the same height: going from parent to parent never
/// mixes them.
pub struct Branch<'store> {
    store: &'store HeaderStore,
    last: BlockHash,
    /// The last block given. Some rules ask for two thousand of them one after the other: the walk goes on from there.
    given: Cell<BlockHash>,
}

impl<'store> Branch<'store> {
    pub fn ending_at(last: BlockHash, store: &'store HeaderStore) -> Self {
        Self { store, last, given: Cell::new(last) }
    }
}

impl HeaderAncestry for Branch<'_> {
    fn header_at(&self, height: BlockHeight) -> Option<AncestorHeader> {
        let mut hash = self.given.get();
        if self.store.known.get(&hash)?.height < height.value() {
            hash = self.last;
        }
        let mut known = self.store.known.get(&hash)?;
        while known.height > height.value() {
            hash = known.parent;
            known = self.store.known.get(&hash)?;
        }
        self.given.set(hash);
        (known.height == height.value()).then_some(known.header)
    }
}

impl HeaderStore {
    pub fn new(network: &'static ChainParameters) -> HeaderStore {
        HeaderStore { network, known: HashMap::new(), best: None }
    }

    /// The height and the hash of the last block to follow.
    pub fn tip(&self) -> Option<(u32, BlockHash)> {
        let hash = self.best?;
        Some((self.known.get(&hash)?.height, hash))
    }

    /// Whether the chain to follow has the least work that the whole chain of this network has. Until then, anybody can fill this store
    /// with easy headers: give each stranger a store of its own.
    pub fn is_whole(&self) -> bool {
        let best = self.best.and_then(|best| self.known.get(&best));
        best.is_some_and(|best| U256::from(best.work) >= self.network.minimum_chain_work())
    }

    /// Takes one header, from anybody. An error is not a verdict: a header is missing from the store.
    pub fn receive(
        &mut self,
        header: &BlockHeader,
        now: UnixTimeSeconds,
    ) -> Result<Answer, ContextError> {
        let hash = header.block_hash();
        if self.known.contains_key(&hash) {
            return Ok(Answer::AlreadyKnown);
        }
        let parent = header.previous_block_hash;
        let work = ChainWork::of_target(header.bits);
        let header_of_past = AncestorHeader::from(header);
        // The first block of a network is known, not checked.
        if hash == self.network.genesis_block_hash() {
            let known = Known { header: header_of_past, parent, height: 0, work };
            return Ok(self.keep(hash, known));
        }
        let Some(before) = self.known.get(&parent).copied() else {
            return Ok(Answer::AskForItsParent);
        };
        let height = self.tip().map_or(0, |(height, _)| height);
        if self.is_whole() && before.height + LONGEST_WAY_BACK < height {
            return Ok(Answer::TooFarBehind);
        }
        if let Some(refusal) = self.refusal_of(header, before.height, now)? {
            return Ok(refusal);
        }
        let known = Known {
            header: header_of_past,
            parent,
            height: before.height + 1,
            work: before.work.plus(work),
        };
        Ok(self.keep(hash, known))
    }

    fn refusal_of(
        &self,
        header: &BlockHeader,
        parent_height: u32,
        now: UnixTimeSeconds,
    ) -> Result<Option<Answer>, ContextError> {
        let parent = header.previous_block_hash;
        let context = HeaderContext {
            network: self.network.consensus(),
            parent_height: BlockHeight::new(parent_height),
            ancestry: &Branch::ending_at(parent, self),
            current_time: now,
        };
        match check_header(header, &context) {
            Ok(()) => Ok(None),
            Err(HeaderCheckError::Invalid(rule)) if rule.is_deterministic() => {
                Ok(Some(Answer::Refused(rule.explanation())))
            }
            Err(HeaderCheckError::Invalid(_)) => Ok(Some(Answer::AskAgainLater)),
            Err(HeaderCheckError::Context(missing)) => Err(missing),
        }
    }

    /// The most work wins, not the longest. At equal work, the first seen stays.
    fn keep(&mut self, hash: BlockHash, known: Known) -> Answer {
        self.known.insert(hash, known);
        let best = self.best.and_then(|best| self.known.get(&best));
        if best.is_some_and(|best| known.work <= best.work) {
            return Answer::Accepted;
        }
        let previous = self.best.replace(hash);
        match previous {
            Some(previous) if previous != known.parent => {
                Answer::NewChain { undo_after: self.last_shared_height(previous, hash) }
            }
            _ => Answer::Accepted,
        }
    }

    /// The height of the last block that two branches share.
    fn last_shared_height(&self, mut one: BlockHash, mut other: BlockHash) -> u32 {
        while one != other {
            let (Some(first), Some(second)) = (self.known.get(&one), self.known.get(&other)) else {
                return 0;
            };
            if first.height >= second.height {
                one = first.parent;
            }
            if second.height >= first.height {
                other = second.parent;
            }
        }
        self.known.get(&one).map_or(0, |shared| shared.height)
    }
}

/// Takes what one source sent, and tells `say` what somebody should know. The first bad header ends it: those after it follow it.
pub fn receive_all(
    store: &mut HeaderStore,
    headers: &[BlockHeader],
    now: UnixTimeSeconds,
    say: &mut impl FnMut(String),
) -> Result<(), ContextError> {
    if store.is_whole() {
        return send_to(store, headers, now, say);
    }
    let mut alone = HeaderStore::new(store.network);
    send_to(&mut alone, headers, now, say)?;
    if !alone.is_whole() {
        say("too little work: these headers are not the whole chain, or not the real one"
            .to_owned());
        return Ok(());
    }
    *store = alone; // the first whole chain: the store had none before
    Ok(())
}

fn send_to(
    store: &mut HeaderStore,
    headers: &[BlockHeader],
    now: UnixTimeSeconds,
    say: &mut impl FnMut(String),
) -> Result<(), ContextError> {
    for header in headers {
        let hash = header.block_hash();
        match store.receive(header, now)? {
            Answer::AlreadyKnown | Answer::Accepted => continue,
            Answer::NewChain { undo_after } => {
                say(format!("more work on another branch: undo the blocks after {undo_after}"));
                continue;
            }
            Answer::TooFarBehind => say(format!("{hash} leaves the chain too long ago to win")),
            Answer::AskForItsParent => say(format!("{hash} follows a block that nobody sent")),
            Answer::AskAgainLater => say(format!("{hash} is ahead of the clock: ask again later")),
            Answer::Refused(why) => say(format!("{hash} is refused: {why}")),
        }
        break;
    }
    Ok(())
}
