//! Judges one block after the chain of a node, wherever its parent is.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeSet;
use std::convert::Infallible;
use std::error::Error;

use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::{
    Block, BlockHeader, BlockView, ByteReader, InputView, TransactionEncoding,
};
use bitcoin2050_utxo_store::{Coin, OutPoint, PageStore};
use bitcoin2050_validation::block_times::BlockTimes;
use bitcoin2050_validation::chain::{
    BatchSource, BlockBatch, ChainError, ChainValidator, FeedError, PlacedBatches, PlacedError,
    ReceivedBatch,
};
use bitcoin2050_validation::check::{WITNESS_COMMITMENT_HEADER, WITNESS_RESERVED_VALUE_BYTES};
use bitcoin2050_validation::prepared_set::PreparedSet;

use crate::ledger::{Ledger, Refused};

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Valid {
        height: u32,
    },
    /// Its coinbase has no witness. `submitblock` writes it, and the block is then valid. Sent in another way, it is refused.
    ValidOnceSubmitted {
        height: u32,
    },
    /// The name that nodes give to the rule, and a sentence.
    Refused {
        height: u32,
        why: String,
    },
}

/// An error is not a verdict on the block: the files of the node are damaged, or lack the block before.
pub fn judge(ledger: &Ledger, candidate: Vec<u8>) -> Result<Verdict, Box<dyn Error>> {
    let header = BlockHeader::decode(&mut ByteReader::new(&candidate))
        .map_err(|error| format!("this is not a block: {error}"))?;
    // The coins and the headers as they were just after its parent, or after the last block before it that the node took.
    let parent = header.previous_block_hash;
    let before = ledger.stand_after(&parent)?.ok_or_else(|| {
        format!(
            "prev-blk-not-found: the block before it, {parent}, is not in the files of the node"
        )
    })?;
    if let Some(refusal) = before.refusal {
        return Err(after_a_bad_one(&refusal.why));
    }
    let (coins, headers) = ledger.coins_and_headers()?;
    let never_taken = ledger.bytes_of(&before.never_taken)?;
    let height = u32::try_from(headers.len() + never_taken.len())?;
    let completed = with_the_witness_of_its_coinbase(&candidate)
        .filter(|_| height >= ledger.parameters.consensus().segwit_height().value());
    let is_complete = completed.is_none();
    let candidate = completed.unwrap_or(candidate);
    let view = match BlockView::decode_exact(&candidate) {
        Ok(view) => view,
        Err(error) => {
            return Ok(Verdict::Refused { height, why: format!("not a block: {error}") });
        }
    };
    // The coins of the ledger stay as they are: the block is judged on a copy of those that it touches, after the blocks that the node never took.
    let mut views = vec![view];
    for block in &never_taken {
        views.push(BlockView::decode_exact(block)?);
    }
    let touched = PreparedSet::holding(&coins_touched(&coins, &views)?)?;
    let mut batch = BlockBatch::starting_at(u32::try_from(headers.len())?);
    for block in never_taken.iter().chain([&candidate]) {
        batch.push(block.clone())?;
    }
    match judge_after(&headers, touched, batch, ledger)? {
        Verdict::Refused { height: bad, why } if bad < height => Err(after_a_bad_one(&why)),
        Verdict::Valid { height } if !is_complete => Ok(Verdict::ValidOnceSubmitted { height }),
        verdict => Ok(verdict),
    }
}

fn after_a_bad_one(why: &str) -> Box<dyn Error> {
    format!("bad-prevblk: the block before it is not valid: {why}").into()
}

/// The same block with 32 zeros for the witness of its coinbase, as `submitblock` writes them when the coinbase commits to the witnesses
/// (BIP 141) and has none itself. Nothing for any other block.
fn with_the_witness_of_its_coinbase(candidate: &[u8]) -> Option<Vec<u8>> {
    const COMMITMENT_BYTES: usize = WITNESS_COMMITMENT_HEADER.len() + 32;
    let mut block = Block::decode_exact(candidate).ok()?;
    let coinbase = block.transactions.first_mut()?;
    let commits = coinbase.outputs.iter().map(|output| &output.script_pubkey).any(|script| {
        script.len() >= COMMITMENT_BYTES && script.starts_with(&WITNESS_COMMITMENT_HEADER)
    });
    let input = coinbase.inputs.first_mut()?;
    if !commits || !input.witness.is_empty() {
        return None;
    }
    input.witness.push(&[0; WITNESS_RESERVED_VALUE_BYTES]);
    Some(block.encode(TransactionEncoding::WithWitness))
}

/// Those that these blocks spend, and those already there under the name of a coin that they make, which would be refused. Each of them once: a bad block
/// may spend the same coin twice.
fn coins_touched(
    coins: &PageStore,
    blocks: &[BlockView<'_>],
) -> Result<Vec<(OutPoint, Coin)>, Box<dyn Error>> {
    let mut names = BTreeSet::new();
    let all = blocks
        .iter()
        .flat_map(|block| block.transactions.iter().zip(block.transaction_identifiers()));
    for (transaction, own) in all {
        let spent = transaction.inputs().iter().map(InputView::previous_output);
        names.extend(spent.map(|coin| (*coin.txid.as_hash().as_bytes(), coin.output_index)));
        let made = (0..).zip(transaction.outputs());
        names.extend(made.map(|(index, _)| (*own.txid.as_hash().as_bytes(), index)));
    }
    let names: Vec<OutPoint> =
        names.into_iter().map(|(txid, output_index)| OutPoint { txid, output_index }).collect();
    let found = coins.coins(&names)?;
    Ok(names.into_iter().zip(found).filter_map(|(name, coin)| Some((name, coin?))).collect())
}

fn judge_after(
    headers: &[BlockHeader],
    coins: PreparedSet,
    batch: BlockBatch,
    ledger: &Ledger,
) -> Result<Verdict, Box<dyn Error>> {
    let height = batch.first_height() + u32::try_from(batch.len())? - 1;
    let parameters: &ChainParameters = ledger.parameters;
    let times = BlockTimes::new(0, headers.iter().map(|header| header.time).collect());
    let (first, later) = headers.split_first().ok_or("the first header is missing")?;
    let placed = PlacedBatches::after(first, later, Alone(Some(batch)), parameters);
    let network = parameters.network();
    let mut validator =
        ChainValidator::resuming(coins, times, network, &ledger.verifier, ledger.options);
    let refused = match validator.validate_every_batch_of(placed) {
        Ok(_) => return Ok(Verdict::Valid { height }),
        Err(FeedError::Validation(ChainError::InvalidBlock(invalid))) => {
            Refused::by_itself(&invalid)
        }
        Err(FeedError::Source(PlacedError::OutOfPlace(refusal))) => {
            Refused::for_its_place(&refusal)
        }
        Err(other) => return Err(other.to_string().into()),
    };
    Ok(Verdict::Refused { height: refused.height, why: refused.why })
}

/// The one block to judge.
struct Alone(Option<BlockBatch>);

impl BatchSource for Alone {
    type Error = Infallible;

    fn next_batch(&mut self) -> Option<Result<ReceivedBatch, Infallible>> {
        self.0.take().map(|batch| Ok(ReceivedBatch { batch, decoded_blocks: None }))
    }
}
