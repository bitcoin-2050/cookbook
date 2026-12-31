//! A script cut in words: its operations, and what it holds.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_script::operation_name;

use crate::numbers::bytes_of;

const LONGEST_DIRECT_PUSH: u8 = 75;
const PUSHDATA1: u8 = 76;
const PUSHDATA2: u8 = 77;
const PUSHDATA4: u8 = 78;
const MINUS_1: u8 = 0x4f;
const NUMBER_1: u8 = 0x51;
const NUMBER_16: u8 = 0x60;
/// A script that holds one of these is refused, even when it does not run it.
const NEVER: [&str; 17] = [
    "CAT", "SUBSTR", "LEFT", "RIGHT", "INVERT", "AND", "OR", "XOR", "2MUL", "2DIV", "MUL", "DIV",
    "MOD", "LSHIFT", "RSHIFT", "VERIF", "VERNOTIF",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word {
    /// `CHECKSIG`, without its `OP_`.
    Operation(&'static str),
    /// Bytes to put on the stack: a key, a hash, a number. They end in the script before the byte `end`.
    Data { bytes: Vec<u8>, end: usize },
}

impl Word {
    pub fn data(&self) -> Option<&[u8]> {
        match self {
            Word::Data { bytes, .. } => Some(bytes),
            Word::Operation(_) => None,
        }
    }
}

/// The words of a script, or why nobody can ever run it.
pub fn words_of(script: &[u8]) -> Result<Vec<Word>, String> {
    let mut words = Vec::new();
    let mut open_ifs = 0_usize;
    let mut rest = script;
    while let Some((&code, after)) = rest.split_first() {
        let place = script.len() - rest.len();
        let cut = || format!("the script is cut at byte {place}: nobody could ever spend");
        let (size_bytes, after) = match code {
            1..=LONGEST_DIRECT_PUSH => (usize::from(code), after),
            PUSHDATA1 => size_on::<1>(after).ok_or_else(cut)?,
            PUSHDATA2 => size_on::<2>(after).ok_or_else(cut)?,
            PUSHDATA4 => size_on::<4>(after).ok_or_else(cut)?,
            _ => (0, after),
        };
        let (data, after) = after.split_at_checked(size_bytes).ok_or_else(cut)?;
        rest = after;
        let end = script.len() - rest.len();
        let word = match code {
            0..=PUSHDATA4 => Word::Data { bytes: data.to_vec(), end },
            MINUS_1 => Word::Data { bytes: bytes_of(-1), end },
            NUMBER_1..=NUMBER_16 => Word::Data { bytes: vec![code - NUMBER_1 + 1], end },
            _ => {
                let name = operation_name(code).and_then(|name| name.strip_prefix("OP_"));
                Word::Operation(name.ok_or_else(|| format!("byte {place} is no operation"))?)
            }
        };
        match word {
            Word::Operation("IF" | "NOTIF") => open_ifs += 1,
            Word::Operation("ELSE") if open_ifs == 0 => {
                return Err("an ELSE belongs to no IF: nobody could ever spend".to_owned());
            }
            Word::Operation("ENDIF") => {
                open_ifs = open_ifs.checked_sub(1).ok_or("an ENDIF closes nothing")?;
            }
            Word::Operation(name) if NEVER.contains(&name) => {
                return Err(format!("it uses {name}, that no node runs: nobody could ever spend"));
            }
            _ => {}
        }
        words.push(word);
    }
    if open_ifs > 0 {
        return Err("an IF has no ENDIF: nobody could ever spend".to_owned());
    }
    Ok(words)
}

/// A size written on so many bytes, the smallest first.
fn size_on<const BYTES: usize>(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let (size, rest) = bytes.split_first_chunk::<BYTES>()?;
    Some((size.iter().rev().fold(0, |sum, byte| sum << 8 | usize::from(*byte)), rest))
}
