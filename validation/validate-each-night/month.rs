//! What a night found, in words, and a thirtieth of the old blocks each night: in a month, the whole chain was read again.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::branches::cut_in_words;
use crate::ledger::{Ledger, Step, write_whole};
use crate::old_blocks::damaged_block;

const NIGHTS: usize = 30;

/// What somebody has to hear, and nothing on a good night. `catch_up` gives no error for a block that is refused or lost: the ledger is right up to there.
pub fn trouble_of(step: &Step) -> Option<String> {
    if let Some(refusal) = &step.refusal {
        return Some(format!("block {} is BAD: {}", refusal.height, refusal.why));
    }
    if step.lost.is_some() {
        return step.lost_in_words();
    }
    let waiting = match step.waiting_blocks {
        0 => return step.cut_after.map(cut_in_words),
        1 => "another one waits for it".to_owned(),
        count => format!("{count} others wait for it"),
    };
    Some(format!("a block is missing or damaged after that: {waiting}"))
}

/// What was read again tonight.
#[derive(Debug, PartialEq, Eq)]
pub struct Part {
    /// By their heights.
    pub blocks: Range<usize>,
    pub damage: Option<String>,
}

/// Reads the next part of the `old_count` first blocks of the chain, those that were valid before tonight. A part with a damaged block is
/// read again the next night, and until the block is right.
pub fn read_a_part_again(ledger: &Ledger, folder: &Path, old_count: usize) -> io::Result<Part> {
    let next = NextBlock(folder.join("read-again"));
    // The chain may be shorter than last night, and the file may be gone or damaged: the month starts again.
    let first = next.read().filter(|first| *first < old_count).unwrap_or(0);
    let end = (first + old_count.div_ceil(NIGHTS)).min(old_count);
    let damage = damaged_block(ledger, first, &ledger.valid_blocks()[first..end]);
    if damage.is_none() {
        next.write(end)?;
    }
    Ok(Part { blocks: first..end, damage })
}

/// The file that holds the height where the next night starts.
struct NextBlock(PathBuf);

impl NextBlock {
    fn read(&self) -> Option<usize> {
        fs::read_to_string(&self.0).ok()?.trim().parse().ok()
    }

    fn write(&self, height: usize) -> io::Result<()> {
        write_whole(&self.0, format!("{height}\n").as_bytes())
    }
}
