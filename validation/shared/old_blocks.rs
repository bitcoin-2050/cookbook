//! Blocks that were valid, read again: a disk loses a bit now and then, and says nothing.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use bitcoin2050_block_files::{BlockReader, IndexedBlock};

use crate::ledger::{Ledger, not_its_header};

/// The first of these blocks, by its height, that no longer holds what its header says. `blocks` starts at `first_height`.
pub fn damaged_block(
    ledger: &Ledger,
    first_height: usize,
    blocks: &[IndexedBlock],
) -> Option<String> {
    let next = AtomicUsize::new(0);
    let look = || {
        let mut reader = BlockReader::new(&ledger.directory);
        loop {
            let place = next.fetch_add(1, Ordering::Relaxed);
            let block = blocks.get(place)?;
            let height = first_height + place;
            let integrity = reader
                .read_block(block)
                .and_then(|bytes| bytes.decode())
                .map(|block| block.integrity());
            match integrity {
                Ok(integrity) if ledger.is_whole(height, integrity) => {}
                Ok(_) => return Some((height, not_its_header(block))),
                Err(error) => return Some((height, error.to_string())),
            }
        }
    };
    let threads = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let found = thread::scope(|scope| {
        let readers: Vec<_> = (0..threads.get()).map(|_| scope.spawn(look)).collect();
        let stopped = |_| Some((first_height, "a thread stopped".to_owned()));
        readers.into_iter().filter_map(|reader| reader.join().unwrap_or_else(stopped)).min()
    });
    found.map(|(height, why)| format!("block {height} is damaged: {why}"))
}
