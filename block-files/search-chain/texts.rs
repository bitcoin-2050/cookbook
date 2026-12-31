//! Looks for a text in everything that people wrote in a chain, with every processor.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use bitcoin2050_block_files::{BlockReader, IndexedBlock, NodeChain, Txid};

use crate::whole_block::read_whole;

/// How much is shown before the text and after it.
pub const BYTES_AROUND: usize = 40;

/// An error that a thread can give back.
pub type Failure = Box<dyn Error + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub height: u32,
    pub txid: Txid,
    /// `input 0`, `witness 0` or `output 3`, and `output 3 to 5` when the text goes on in the next ones.
    pub place: String,
    /// The text, and a little of what is around it.
    pub text: String,
}

/// Calls `found` for each place that holds `wanted`, in no order, and gives how many there are.
pub fn search(
    chain: &NodeChain,
    wanted: &[u8],
    threads: usize,
    found: impl Fn(Finding) -> io::Result<()> + Sync,
) -> Result<usize, Failure> {
    let next_height = AtomicU32::new(0);
    let work = || -> Result<usize, Failure> {
        // A reader for each thread. Whoever is free takes the next block.
        let (mut reader, mut count) = (chain.reader(), 0);
        loop {
            let height = next_height.fetch_add(1, Ordering::Relaxed);
            let Some(block) = chain.block_at(height) else { return Ok(count) };
            // An error stops the others too: there is no block at that height.
            count += search_block(&mut reader, (height, block), wanted, &found)
                .inspect_err(|_| next_height.store(u32::MAX / 2, Ordering::Relaxed))?;
        }
    };
    thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let stopped = |_| Err("a thread stopped".into());
        workers.into_iter().map(|worker| worker.join().unwrap_or_else(stopped)).sum()
    })
}

fn search_block(
    reader: &mut BlockReader<'_>,
    (height, block): (u32, &IndexedBlock),
    wanted: &[u8],
    found: impl Fn(Finding) -> io::Result<()>,
) -> Result<usize, Failure> {
    let mut count = 0;
    for transaction in &read_whole(reader, height, block)?.transactions {
        let (inputs, outputs) = (transaction.inputs().iter(), transaction.outputs().iter());
        let mut places = Places { wanted, found: Vec::new() };
        // Each script as it is.
        for (number, input) in inputs.clone().enumerate() {
            places.look_in("input", number, input.script_sig());
        }
        for (number, output) in outputs.clone().enumerate() {
            places.look_in("output", number, output.script_pubkey());
        }
        // Then what all of them hold, end to end, in each way that people have cut a text.
        let given = inputs.clone().map(|input| pieces_of(input.script_sig()));
        places.look_across("input", given.clone());
        places.look_across("input", given.map(|pieces| pieces.flat_map(pieces_of)));
        let given = inputs.map(|input| input.witness().items());
        places.look_across("witness", given.clone());
        places.look_across("witness", given.map(|items| items.flat_map(pieces_of)));
        places.look_across("output", outputs.map(|output| pieces_of(output.script_pubkey())));

        count += places.found.len();
        for Place { kind, first, last, text } in places.found {
            let txid = transaction.identifiers().txid;
            let and_next = if last > first { format!(" to {last}") } else { String::new() };
            found(Finding { height, txid, place: format!("{kind} {first}{and_next}"), text })?;
        }
    }
    Ok(count)
}

/// The places of a transaction that hold the text, each of them once.
struct Places<'text> {
    wanted: &'text [u8],
    found: Vec<Place>,
}

/// The text starts in this input or output, and may end in a later one.
struct Place {
    kind: &'static str,
    first: usize,
    last: usize,
    text: String,
}

impl Places<'_> {
    fn look_in(&mut self, kind: &'static str, number: usize, script: &[u8]) {
        if let Some(text) = text_around(script, self.wanted) {
            self.found.push(Place { kind, first: number, last: number, text });
        }
    }

    /// The same for a text that is cut. `scripts` gives the pieces of each input, or of each output, in their order.
    fn look_across<'block, Pieces: Iterator<Item = &'block [u8]>>(
        &mut self,
        kind: &'static str,
        scripts: impl Iterator<Item = Pieces>,
    ) {
        let (mut joined, mut ends) = (Vec::new(), Vec::new());
        for pieces in scripts {
            pieces.for_each(|piece| joined.extend(piece));
            ends.push(joined.len());
        }
        let number_at = |place: usize| ends.partition_point(|end| *end <= place);
        let mut from = 0;
        while let Some(start) = place_of(self.wanted, &joined, from) {
            let end = start + self.wanted.len();
            let (first, last) = (number_at(start), number_at(end - 1));
            if !self.found.iter().any(|place| (place.kind, place.first) == (kind, first)) {
                let text = around(&joined, start, end);
                self.found.push(Place { kind, first, last, text });
            }
            from = ends.get(first).copied().unwrap_or(end); // once for each script is enough
        }
    }
}

/// What a script holds, without the marks of the keys. It takes 520 bytes at a time, so whoever writes a longer text cuts it, anywhere.
pub fn pieces_of(script: &[u8]) -> impl Iterator<Item = &[u8]> + Clone {
    let mut rest = script;
    std::iter::from_fn(move || {
        loop {
            let (&operation, after) = rest.split_first()?;
            // An operation up to 75 is the size of what follows. The three after it say how many bytes the size takes.
            let size_bytes = match operation {
                1..=75 => 0,
                76 => 1,
                77 => 2,
                78 => 4,
                _ => {
                    rest = after;
                    continue;
                }
            };
            let (size, after) = after.split_at_checked(size_bytes)?;
            let size = size.iter().rev().fold(0, |size, byte| size << 8 | usize::from(*byte));
            let size = if size_bytes == 0 { usize::from(operation) } else { size };
            let (held, after) = after.split_at(size.min(after.len()));
            rest = after;
            return Some(without_mark_of_a_key(held));
        }
    })
}

/// A public key starts with 2 or 3 before 32 bytes, with 4 before 64. Whoever writes a text in place of keys has to leave this byte.
fn without_mark_of_a_key(piece: &[u8]) -> &[u8] {
    match piece {
        [2 | 3, text @ ..] if text.len() == 32 => text,
        [4, text @ ..] if text.len() == 64 => text,
        _ => piece,
    }
}

/// The first place of `bytes` that holds `wanted`, from `start` on.
fn place_of(wanted: &[u8], bytes: &[u8], start: usize) -> Option<usize> {
    // The first byte alone says no nearly everywhere, and is faster to compare.
    let may_start = |part: &[u8]| part.first() == wanted.first();
    let mut parts = bytes.get(start..)?.windows(wanted.len());
    Some(start + parts.position(|part| may_start(part) && part == wanted)?)
}

/// The first place of `bytes` that holds `wanted`, with a little of what is around it.
pub fn text_around(bytes: &[u8], wanted: &[u8]) -> Option<String> {
    let start = place_of(wanted, bytes, 0)?;
    Some(around(bytes, start, start + wanted.len()))
}

/// What is not a letter is shown as a dot.
fn around(bytes: &[u8], start: usize, end: usize) -> String {
    let shown = start.saturating_sub(BYTES_AROUND)..bytes.len().min(end + BYTES_AROUND);
    let text = String::from_utf8_lossy(bytes.get(shown).unwrap_or_default());
    let as_a_dot = |letter: char| letter == char::REPLACEMENT_CHARACTER || letter.is_control();
    text.chars().map(|letter| if as_a_dot(letter) { '.' } else { letter }).collect()
}
