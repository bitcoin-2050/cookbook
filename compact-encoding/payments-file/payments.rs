//! The payments of blocks, an amount and a script each, in a file as small as it gets, that never gives back a wrong one.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashSet;
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufWriter, Write};
use std::path::Path;

use bitcoin2050_compact_encoding::{
    OutputScriptKind, StreamCursor, append_output_script, classify_output_script, open_container,
    write_container, write_leb128,
};
use bitcoin2050_primitives::{Block, BlockIntegrity, hex};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::blocks::{parts_after, read_block, write_block};
use crate::new_file::NewFile;

/// The first bytes of the file. Another file given by mistake is told apart.
const FILE_MARK: &[u8; 8] = b"payments";
/// The first byte of each block: change it when the format does.
const FORMAT_VERSION: u8 = 2;
/// A damage costs the payments of one block, not the whole file.
pub const PAYMENTS_PER_BLOCK: usize = 10_000;
/// Far above a block of ordinary payments: what announces more is damaged.
const MAX_BLOCK_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payment {
    pub amount_sats: u64,
    pub script: Vec<u8>,
}

/// What could be read of a file, and what could not.
pub struct Reading {
    pub payments: Vec<Payment>,
    pub damages: Vec<String>,
    /// How many payments the file was given: each of its blocks says it. `None` when no block can be read.
    pub given: Option<u64>,
}

impl Reading {
    /// In words, or `None` when every payment is there. A file cut just between two blocks shows no damage: the count alone tells.
    pub fn what_is_missing(&self) -> Option<String> {
        let read = self.payments.len() as u64;
        if self.damages.is_empty() && self.given == Some(read) {
            return None;
        }
        let count = match self.given {
            Some(1) => format!("{read} of its 1 payment can be read"),
            Some(given) => format!("{read} of its {given} payments can be read"),
            None => "none of its payments can be read".to_owned(),
        };
        let mut words = self.damages.clone();
        words.push(count);
        Some(words.join(", "))
    }
}

/// Every output of the blocks, in order: one block a line, in hexadecimal.
pub fn payments_of(blocks: impl BufRead) -> Result<Vec<Payment>, Box<dyn Error>> {
    let mut payments = Vec::new();
    let mut known_blocks = HashSet::new();
    for (number, line) in (1..).zip(blocks.lines()) {
        let in_line = |error: &dyn std::fmt::Display| format!("line {number}: {error}");
        let line = line.map_err(|error| in_line(&error))?;
        if line.trim().is_empty() {
            continue;
        }
        let bytes = hex::decode(line.trim()).map_err(|error| in_line(&error))?;
        let block = Block::decode_exact(&bytes).map_err(|error| in_line(&error))?;
        // One bit changed in an amount makes another amount: the header knows it, through the hash of every transaction.
        if block.integrity() == BlockIntegrity::OtherTransactions {
            return Err(in_line(&"a transaction of this block is damaged").into());
        }
        if !known_blocks.insert(block.block_hash()) {
            continue; // written twice in the file, it pays once
        }
        for output in block.transactions.iter().flat_map(|transaction| &transaction.outputs) {
            let amount_sats = output.value.0.try_into().map_err(|error| in_line(&error))?;
            payments.push(Payment { amount_sats, script: output.script_pubkey.to_vec() });
        }
    }
    if known_blocks.is_empty() {
        return Err("there is no block in it".into()); // the node did not answer, for example
    }
    Ok(payments)
}

/// Gives the size of the file. It has its name once it is whole, and never takes that of another one.
pub fn write_payments(path: &Path, payments: &[Payment]) -> Result<u64, Box<dyn Error>> {
    let mut file = BufWriter::new(NewFile::create(path)?);
    file.write_all(FILE_MARK)?;
    let mut size = FILE_MARK.len() as u64;
    // zstd ends each block with a checksum: without it, a damaged hash would be read as another hash.
    let options = EncoderOptions::new(CompressionLevel::DEFAULT);
    let mut blocks: Vec<&[Payment]> = payments.chunks(PAYMENTS_PER_BLOCK).collect();
    if blocks.is_empty() {
        blocks.push(&[]); // it says that there is nothing to miss
    }
    for block in blocks {
        let content = pack_block(block, payments.len());
        if content.len() > MAX_BLOCK_BYTES {
            return Err("these scripts are too large: put fewer payments in a block".into());
        }
        size += write_block(&mut file, &compress(&content, &options))?;
    }
    file.into_inner()?.keep()?;
    Ok(size)
}

/// Each kind of value in its own stream: what looks alike compresses better side by side.
fn pack_block(payments: &[Payment], given: usize) -> Vec<u8> {
    let (mut amounts, mut templates) = (Vec::new(), Vec::new());
    let (mut hashes, mut other_script_sizes) = (Vec::new(), Vec::new());
    write_leb128(&mut amounts, given as u64);
    write_leb128(&mut amounts, payments.len() as u64);
    for payment in payments {
        write_leb128(&mut amounts, payment.amount_sats);
        let script = classify_output_script(&payment.script);
        templates.push(script.kind.code());
        if script.kind.payload_size_bytes().is_none() {
            write_leb128(&mut other_script_sizes, script.stored_bytes.len() as u64);
        }
        hashes.extend_from_slice(script.stored_bytes);
    }
    write_container(FORMAT_VERSION, &[&amounts, &templates, &other_script_sizes, &hashes])
}

/// The payments of one block, and how many the whole file was given.
fn unpack_block(packed: &[u8]) -> Result<(Vec<Payment>, u64), Box<dyn Error>> {
    let limits = DecoderLimits::for_output(MAX_BLOCK_BYTES as u64);
    let content = decompress(packed, &limits, None)?;
    let [amounts, templates, other_script_sizes, hashes] =
        open_container(&content, FORMAT_VERSION)?;
    let mut amounts = StreamCursor::new("amounts", amounts);
    let mut templates = StreamCursor::new("templates", templates);
    let mut other_script_sizes = StreamCursor::new("other script sizes", other_script_sizes);
    let mut hashes = StreamCursor::new("hashes", hashes);

    let given = amounts.read_leb128()?;
    let count = amounts.read_count()?;
    let mut payments = Vec::with_capacity(count);
    for _ in 0..count {
        let amount_sats = amounts.read_leb128()?;
        let template =
            OutputScriptKind::from_code(templates.read_byte()?).ok_or("unknown script template")?;
        let stored_size = match template.payload_size_bytes() {
            Some(size) => size,
            None => other_script_sizes.read_leb128_usize()?,
        };
        let mut script = Vec::new();
        append_output_script(template, hashes.read_bytes(stored_size)?, &mut script)?;
        payments.push(Payment { amount_sats, script });
    }
    for stream in [amounts, templates, other_script_sizes, hashes] {
        stream.expect_end()?;
    }
    Ok((payments, given))
}

/// Reads every block that is whole, and says which parts of the file are not.
pub fn read_payments(path: &Path) -> Result<Reading, Box<dyn Error>> {
    let mut file = File::open(path)?;
    let parts = parts_after(FILE_MARK, &mut file, |packed| unpack_block(packed).is_ok())?;
    let parts = parts.ok_or("this is not a file of payments")?;
    let mut reading = Reading { payments: Vec::new(), damages: Vec::new(), given: None };
    for block in &parts.blocks {
        match unpack_block(&read_block(&mut file, block)?) {
            Ok((payments, given)) => {
                reading.payments.extend(payments);
                reading.given = Some(given);
            }
            Err(error) => {
                reading.damages.push(format!("bytes {} to {}: {error}", block.start, block.end));
            }
        }
    }
    for hole in parts.holes {
        reading.damages.push(format!("bytes {} to {}: cut or damaged", hole.start, hole.end));
    }
    Ok(reading)
}
