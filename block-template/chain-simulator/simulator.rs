//! Mines a chain in memory: each block on the one before, with transactions that spend the coins of the blocks before.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::{
    AssemblerOptions, TemplateBuilder, TemplateChain, TemplateError, TemplateRequest,
};
use bitcoin2050_consensus::{UnixTimeSeconds, check_proof_of_work};
use bitcoin2050_primitives::{
    Block, OutPoint, SerializedAmount, Transaction, TransactionEncoding, TransactionInput,
    TransactionOutput, Witness, hex,
};
use bitcoin2050_script::{SignatureVerifier, SpentOutput};

use crate::memory_chain::MemoryChain;
use crate::waiting::Waiting;

/// A reward can be spent this many blocks later, no sooner: the simulation starts with as many empty blocks.
const BLOCKS_BEFORE_SPENDING: u32 = 100;
const SECONDS_BETWEEN_BLOCKS: u32 = 600;
const TRANSACTIONS_PER_BLOCK: u64 = 4;
/// The script `OP_TRUE`, that anybody can spend, behind its hash (P2WSH): nothing to sign.
const OP_TRUE: u8 = 0x51;
pub const ANYONE_CAN_SPEND: &str =
    "00204ae81572f06e1b88fd5ced7a1a000945432e83e1551e6f721ee9c00b8cc33260";

/// A hundred empty blocks, then `busy_blocks` with transactions, the last one at `end_time`.
pub fn simulate(busy_blocks: u32, end_time: u32) -> Result<Vec<Block>, Box<dyn Error>> {
    let script = hex::decode(ANYONE_CAN_SPEND)?;
    let miner = Miner::new();
    let (mut chain, mut waiting) = (MemoryChain::new(), Waiting::default());

    let last_height = BLOCKS_BEFORE_SPENDING + busy_blocks;
    for height in 1..=last_height {
        let old_enough = height.checked_sub(BLOCKS_BEFORE_SPENDING).and_then(|old| chain.at(old));
        if let Some(old_block) = old_enough.and_then(|old| old.block.as_ref()) {
            add_a_chain_of_payments(&mut waiting, &old_block.transactions[0], &script)?;
        }
        let time = end_time - (last_height - height) * SECONDS_BETWEEN_BLOCKS;
        let block = miner.mine(&chain, &mut waiting, &script, time)?;
        waiting.forget(&block)?;
        chain.take(block);
    }
    Ok(chain.into_blocks())
}

/// Spends the reward `of` a block, then what that leaves, and so on: each one pays more than the one before.
pub fn add_a_chain_of_payments(
    waiting: &mut Waiting,
    of: &Transaction,
    script: &[u8],
) -> Result<(), Box<dyn Error>> {
    let mut spent = of.clone();
    for step in 1..=TRANSACTIONS_PER_BLOCK {
        let next = payment(&spent, 200 * step, script)?;
        let coin = SpentOutput::try_from(&spent.outputs[0])?;
        waiting.add(next.encode(TransactionEncoding::WithWitness), &[coin])?;
        spent = next;
    }
    Ok(())
}

/// Spends the first output of `spent`, leaves `fee_sats` to the miner, and pays the rest to `script`.
pub fn payment(
    spent: &Transaction,
    fee_sats: u64,
    script: &[u8],
) -> Result<Transaction, Box<dyn Error>> {
    let left_sats = spent.outputs[0].value.0 - i64::try_from(fee_sats)?;
    Ok(Transaction {
        version: 2,
        inputs: vec![TransactionInput {
            previous_output: OutPoint { txid: spent.txid(), output_index: 0 },
            script_sig: Vec::new(),
            sequence: 0xffff_fffd,
            // For a script behind its hash: what it asks for, nothing here, then the script.
            witness: Witness::from_items([[OP_TRUE]]),
        }],
        outputs: vec![TransactionOutput {
            value: SerializedAmount(left_sats),
            script_pubkey: script.to_vec().into(),
        }],
        lock_time: 0,
    })
}

pub struct Miner {
    verifier: SignatureVerifier,
    scripts: ScriptExecutionCache,
}

impl Miner {
    pub fn new() -> Self {
        Self { verifier: SignatureVerifier::new(), scripts: ScriptExecutionCache::new() }
    }

    /// The next block of `chain`, whose reward goes to `payout`. A transaction that a node would refuse makes the whole
    /// block be refused: it is taken out of those that wait, and the block is made again.
    pub fn mine(
        &self,
        chain: &MemoryChain,
        waiting: &mut Waiting,
        payout: &[u8],
        time: u32,
    ) -> Result<Block, Box<dyn Error>> {
        let builder = TemplateBuilder::new(chain, &self.verifier, &self.scripts);
        let request = TemplateRequest {
            now: UnixTimeSeconds::new(time.into()),
            coinbase_output_script: payout,
            options: AssemblerOptions::DEFAULT,
        };
        let template = loop {
            match builder.build(waiting, &request) {
                Ok(built) => break built.template,
                Err(TemplateError::Invalid(refusal)) => {
                    let at_fault = builder.refused_transaction(waiting, &request, &refusal)?;
                    let txid = at_fault.ok_or_else(|| refusal.to_string())?;
                    eprintln!("transaction {txid} is taken out: {refusal}");
                    waiting.remove(&[txid])?;
                }
                Err(other) => return Err(other.into()),
            }
        };
        let mut block = template.to_block();
        // On regtest, one nonce out of two is good.
        while check_proof_of_work(&block.header, chain.network()).is_err() {
            block.header.nonce += 1;
        }
        Ok(block)
    }
}
