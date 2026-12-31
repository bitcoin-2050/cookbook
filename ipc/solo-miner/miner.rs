//! Mines on the blocks that a node prepares.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use bitcoin2050_consensus::{NetworkParameters, check_proof_of_work};
use bitcoin2050_ipc::node_client::{
    BlockTemplateClient, CoinbaseFields, CreateOptions, MiningClient, Solution, WaitOptions,
};
use bitcoin2050_primitives::{
    BlockHeader, ByteReader, Hash256, MerkleRoot, OutPoint, SerializedAmount, Transaction,
    TransactionEncoding, TransactionInput, TransactionOutput, Witness,
};

/// What you like, in the block. The script of a coinbase takes 100 bytes at most, the height included.
pub const MARK: &[u8] = b"/my-miner/";
/// Between two batches of nonces, the miner looks whether better work arrived.
const NONCES_PER_BATCH: u32 = 1 << 16;
/// New fees worth leaving the block being mined.
const WORTHWHILE_FEES_SATS: i64 = 10_000;
const CATCHING_UP: &str = "the node still fetches the chain, and gives no block to mine before the last one: ask it again later";
/// The node answers after a minute even without a better block, which shows that it is still there.
const LONGEST_WAIT_MS: f64 = 60_000.0;
/// What the node says of a good block that is not its last one, and of one that it has already.
const NOT_THE_LAST: [&str; 2] = ["inconclusive", "duplicate"];

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Accepted(BlockHeader),
    BetterWork,
    /// The node had the block of somebody else first. Ours is good, and pays nobody.
    CameSecond,
    /// No nonce works: a real miner changes its mark, or the time.
    NoNonceLeft,
}

/// Before its last block, a node makes whoever asks wait. A test chain whose blocks are old looks the same to it, and when nobody else mines there, it
/// would wait for ever: there, we ask for the block at once.
pub fn new_template(mining: &MiningClient) -> Result<BlockTemplateClient, Box<dyn Error>> {
    let is_test_chain = mining.is_test_chain()?;
    if !is_test_chain && mining.is_initial_block_download()? {
        return Err(CATCHING_UP.into());
    }
    let may_wait = is_test_chain.then_some(false);
    let template = mining.create_new_block(CreateOptions::default(), may_wait)?;
    Ok(template.ok_or("the node gave no block")?)
}

/// Searches a nonce for the block of `template`, and gives the block to the node.
pub fn mine(
    template: &BlockTemplateClient,
    network: &NetworkParameters,
    payout: &[u8],
    better_work: &Receiver<()>,
) -> Result<Outcome, Box<dyn Error>> {
    let coinbase = coinbase_paying(&template.get_coinbase_tx()?, payout)?;
    let mut header = BlockHeader::decode_exact(&template.get_block_header()?)?;
    header.merkle_root = merkle_root(&coinbase, &template.get_coinbase_merkle_path()?)?;
    for nonce in 0..=u32::MAX {
        if nonce % NONCES_PER_BATCH == 0 {
            match better_work.try_recv() {
                Ok(()) => return Ok(Outcome::BetterWork),
                Err(TryRecvError::Disconnected) => return Err("the node is gone".into()),
                Err(TryRecvError::Empty) => {}
            }
        }
        header.nonce = nonce;
        if check_proof_of_work(&header, network).is_ok() {
            return submit(template, &header, &coinbase);
        }
    }
    Ok(Outcome::NoNonceLeft)
}

/// The transaction that pays the miner. What the node asks for comes first, then what we like.
fn coinbase_paying(fields: &CoinbaseFields, payout: &[u8]) -> Result<Transaction, Box<dyn Error>> {
    let mut script_sig = fields.script_sig_prefix.clone();
    script_sig.push(u8::try_from(MARK.len())?);
    script_sig.extend_from_slice(MARK);

    let mut outputs = vec![TransactionOutput {
        value: SerializedAmount(fields.block_reward_remaining_sats),
        script_pubkey: payout.into(),
    }];
    // The commitment to the witnesses is one of them: without it, the block is refused.
    for bytes in &fields.required_outputs {
        let mut reader = ByteReader::new(bytes);
        let value = SerializedAmount(reader.read_i64_le()?);
        let script_pubkey = reader.read_length_prefixed_bytes()?.into();
        outputs.push(TransactionOutput { value, script_pubkey });
    }
    let input = TransactionInput {
        previous_output: OutPoint::NULL,
        script_sig,
        sequence: fields.sequence,
        witness: Witness::from_items(&fields.witness),
    };
    Ok(Transaction {
        version: fields.version.cast_signed(),
        inputs: vec![input],
        outputs,
        lock_time: fields.lock_time,
    })
}

/// The root of the block: the hash of the coinbase, then each hash of the path beside it.
fn merkle_root(coinbase: &Transaction, path: &[Vec<u8>]) -> Result<MerkleRoot, Box<dyn Error>> {
    let mut hash = *coinbase.txid().as_hash().as_bytes();
    for beside in path {
        let wrong_size = |_| format!("the node gave a hash of {} bytes", beside.len());
        let beside: &[u8; 32] = beside.as_slice().try_into().map_err(wrong_size)?;
        hash = *Hash256::double_sha256(&[hash, *beside].concat()).as_bytes();
    }
    Ok(MerkleRoot::from_hash(Hash256::from_bytes(hash)))
}

fn submit(
    template: &BlockTemplateClient,
    header: &BlockHeader,
    coinbase: &Transaction,
) -> Result<Outcome, Box<dyn Error>> {
    let verdict = template.submit_solution(&Solution {
        version: header.version.cast_unsigned(),
        timestamp: header.time,
        nonce: header.nonce,
        coinbase: &coinbase.encode(TransactionEncoding::WithWitness),
    })?;
    if verdict.result {
        return Ok(Outcome::Accepted(*header));
    }
    // A node whose disk is full says `inconclusive` too: a race is lost when there is another block to build on.
    if NOT_THE_LAST.contains(&verdict.reason.as_str()) && has_another_last_block(template, header)?
    {
        return Ok(Outcome::CameSecond);
    }
    Err(format!("the node refused the block: {} {}", verdict.reason, verdict.debug).into())
}

fn has_another_last_block(
    template: &BlockTemplateClient,
    header: &BlockHeader,
) -> Result<bool, Box<dyn Error>> {
    let at_once = WaitOptions { timeout_ms: Some(0.0), fee_threshold_sats: None };
    let Some(next) = template.wait_next(at_once)? else { return Ok(false) };
    let next = BlockHeader::decode_exact(&next.get_block_header()?)?;
    Ok(next.previous_block_hash != header.previous_block_hash)
}

/// Sends a word each time the node has a better block: a new tip, or enough new fees. It comes back when the node is gone.
pub fn watch(mut template: BlockTemplateClient, sender: &Sender<()>) {
    // Without a threshold, only a new tip would count.
    let options = WaitOptions {
        timeout_ms: Some(LONGEST_WAIT_MS),
        fee_threshold_sats: Some(WORTHWHILE_FEES_SATS),
    };
    while let Ok(better) = template.wait_next(options) {
        if let Some(better) = better {
            template = better;
            if sender.send(()).is_err() {
                return;
            }
        } else if template.get_block_header().is_err() {
            return; // it was no minute without a better block: the node has stopped
        }
    }
}
