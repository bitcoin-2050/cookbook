//! The payments that were counted already. Everybody can read a payment in the chain, and show it as their own: each one counts once.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::path::Path;

use bitcoin2050_primitives::hex;

use crate::whole_file::{hold, remove_unfinished, write_whole};

/// What Notepad puts before the first letter of a file.
const MARK_OF_AN_EDITOR: char = '\u{feff}';

/// Writes a payment in the list, or says where it is there already. `coins` are its outputs that pay you, `note` is what you want to read beside
/// them. Two tills that are shown the same payment at the same moment take it once: the second one waits for the list.
pub fn count_once(list: &Path, coins: &[String], note: &str) -> Result<(), String> {
    let _held = hold(list)?;
    remove_unfinished(list)?;
    let named = |error: std::io::Error| format!("{}: {error}", list.display());
    let is_there = list.try_exists().map_err(named)?;
    let mut text = if is_there { fs::read_to_string(list).map_err(named)? } else { String::new() };
    if text.starts_with(MARK_OF_AN_EDITOR) {
        text.remove(0);
    }
    for (number, line) in (1..).zip(text.lines()) {
        if line.trim().is_empty() {
            continue;
        }
        let at_line = |words: &str| format!("{}, line {number}: {words}", list.display());
        let Some(coin) = coin_in(line.split(' ').next().unwrap_or_default()) else {
            return Err(at_line("this is no payment, and nothing was written in this file"));
        };
        if coins.contains(&coin) {
            return Err(at_line("this payment was counted already"));
        }
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n'); // somebody opened the list, and saved it without its last end of line
    }
    for coin in coins {
        text = text + coin + " " + note + "\n";
    }
    write_whole(list, text.as_bytes())
}

/// The transaction and the number of its output, `fd0b…4308:1`, in the one way that this program writes them: a spreadsheet may have put them in
/// capitals. `None` when it is no payment.
fn coin_in(word: &str) -> Option<String> {
    let (transaction, output) = word.split_once(':')?;
    let hash = hex::decode(transaction).ok().filter(|hash| hash.len() == 32)?;
    let output: u32 = output.parse().ok()?;
    Some(format!("{}:{output}", hex::encode(&hash)))
}
