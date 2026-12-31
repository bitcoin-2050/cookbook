//! A file with a block on each line, in hexadecimal, as a node gives them with `getblock <hash> 0`.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use bitcoin2050_primitives::hex;

use crate::new_file::named;

/// No block has more than four million bytes, of two digits each.
const LONGEST_LINE_BYTES: u64 = 8_000_002;

/// Calls `act` with each block and the number of its line, from 1. One block at a time is in memory.
pub fn for_each_block(
    list: &Path,
    mut act: impl FnMut(usize, &[u8]) -> Result<(), Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let mut lines = BufReader::new(File::open(list).map_err(|error| named(list, &error))?);
    for number in 1.. {
        let mut line = String::new();
        let read = lines.by_ref().take(LONGEST_LINE_BYTES).read_line(&mut line);
        if read.map_err(|error| named(list, &error))? == 0 {
            break;
        }
        let done =
            hex::decode(line.trim_end()).map_err(Into::into).and_then(|block| act(number, &block));
        done.map_err(|error| format!("{}, line {number}: {error}", list.display()))?;
    }
    Ok(())
}
