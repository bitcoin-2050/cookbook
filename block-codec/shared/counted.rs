//! A number of blocks, in words.

#![allow(dead_code, reason = "each program takes what it needs")]

/// `1 block`, `2 blocks`.
pub fn blocks(count: usize) -> String {
    if count == 1 { "1 block".to_owned() } else { format!("{count} blocks") }
}

/// What `check` says of the blocks that it read.
pub fn good_ones(count: usize, good: usize) -> String {
    format!("{}, {good} good", blocks(count))
}
