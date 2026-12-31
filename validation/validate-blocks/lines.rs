//! A chain that comes as lines of text, one block a line, validated as it is read.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::{BufRead, Read};
use std::num::NonZeroUsize;

use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::constants::MAX_BLOCK_WEIGHT_UNITS;
use bitcoin2050_primitives::{BlockHeader, ByteReader, hex};
use bitcoin2050_validation::chain::{
    BatchLimits, BatchSource, BlockBatch, ChainValidator, PlacedBatches, ReceivedBatch,
};
use bitcoin2050_validation::prepared_set::PreparedSet;
use bitcoin2050_validation::{PipelineOptions, ScriptVerifier};

/// What a thread takes at once: 32 MB of blocks, or a thousand of them.
const BATCH: BatchLimits = BatchLimits { target_bytes: 32 << 20, max_blocks: 1_000 };

/// Two digits a byte, a byte weighs one at least, and there is some room for spaces. Without a bound, a file made of a single line would
/// fill the memory.
const LONGEST_LINE_BYTES: u64 = 2 * MAX_BLOCK_WEIGHT_UNITS + 100;

/// Hands the blocks over, a batch at a time. The next batch is read while the one before is validated. Write the same around your
/// queue or your connection.
struct Lines<Input> {
    input: Input,
    line_number: usize,
    next_height: u32,
}

impl<Input: BufRead> Lines<Input> {
    /// The next block, or nothing at the end.
    fn next_block(&mut self) -> Result<Option<Vec<u8>>, String> {
        let mut line = String::new();
        loop {
            line.clear();
            self.line_number += 1;
            let in_line =
                |error: &dyn std::fmt::Display| format!("line {}: {error}", self.line_number);
            let mut piece = self.input.by_ref().take(LONGEST_LINE_BYTES + 1);
            let read_bytes = piece.read_line(&mut line).map_err(|error| in_line(&error))?;
            if read_bytes == 0 {
                return Ok(None);
            }
            if read_bytes as u64 > LONGEST_LINE_BYTES {
                return Err(in_line(&"longer than any block"));
            }
            if !line.trim().is_empty() {
                return hex::decode(line.trim()).map(Some).map_err(|error| in_line(&error));
            }
        }
    }

    fn next_batch_of_blocks(&mut self) -> Result<Option<BlockBatch>, String> {
        let mut batch = BlockBatch::starting_at(self.next_height);
        let mut size_bytes = 0;
        while size_bytes < BATCH.target_bytes && batch.len() < BATCH.max_blocks {
            let Some(block) = self.next_block()? else { break };
            size_bytes += block.len();
            batch.push(block).map_err(|error| format!("line {}: {error}", self.line_number))?;
            self.next_height += 1;
        }
        Ok((!batch.is_empty()).then_some(batch))
    }
}

impl<Input: BufRead + Send> BatchSource for Lines<Input> {
    type Error = String;

    fn next_batch(&mut self) -> Option<Result<ReceivedBatch, String>> {
        let batch = self.next_batch_of_blocks().transpose()?;
        Some(batch.map(|batch| ReceivedBatch { batch, decoded_blocks: None }))
    }
}

pub struct ValidChain {
    /// Of the last block.
    pub height: u32,
    /// The coins that the chain leaves.
    pub coins: PreparedSet,
}

/// Every signature and every rule, from the first block of the network on. An error says which block breaks which rule.
pub fn validate(
    input: impl BufRead + Send,
    parameters: &ChainParameters,
) -> Result<ValidChain, String> {
    let mut lines = Lines { input, line_number: 0, next_height: 1 };
    // The first block of a network is known: it is recognised, not validated.
    let first = lines.next_block()?.ok_or("there is no block")?;
    let first_header = BlockHeader::decode(&mut ByteReader::new(&first))
        .map_err(|error| format!("line 1: {error}"))?;

    let verifier = ScriptVerifier::new();
    let threads = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let options = PipelineOptions::with_threads(threads);
    let coins = PreparedSet::new();
    let mut validator =
        ChainValidator::starting_at_genesis(coins, &first, parameters, &verifier, options)
            .map_err(|error| error.to_string())?;
    let mut height = 0;
    // Checks what depends on the headers before: the order, the difficulty, the times, the lock times.
    let placed =
        PlacedBatches::after(&first_header, &[], Counted(&mut lines, &mut height), parameters);
    validator.validate_every_batch_of(placed).map_err(|error| error.to_string())?;
    let coins = validator.finish().map_err(|error| error.to_string())?.set;
    Ok(ValidChain { height, coins })
}

/// Remembers the height of the last block handed over.
struct Counted<'source, Input>(&'source mut Lines<Input>, &'source mut u32);

impl<Input: BufRead + Send> BatchSource for Counted<'_, Input> {
    type Error = String;

    fn next_batch(&mut self) -> Option<Result<ReceivedBatch, String>> {
        let batch = self.0.next_batch();
        *self.1 = self.0.next_height - 1;
        batch
    }
}
