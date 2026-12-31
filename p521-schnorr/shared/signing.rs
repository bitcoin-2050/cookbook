//! Signs a text or a file, and checks it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::Write;
use std::ops::RangeInclusive;
use std::path::Path;

use bitcoin2050_p521_schnorr::{PublicKey, SIGNATURE_BYTES, SecretKey};
use bitcoin2050_primitives::hex;

use crate::files::{Readers, hash_of, named, read_small, write_new};
use crate::keys::{MOST_BYTES_OF_A_LINE, bytes_of_digits, fresh_bytes};

/// Those of Unicode, for a line and for a paragraph. The others are control characters.
const LINE_ENDS: [char; 2] = ['\u{2028}', '\u{2029}'];
/// What shows nothing on a screen, or turns the letters around it: `pay 5 €<U+202E>001` shows `pay 5 €100`. Those that Unicode names
/// `Default_Ignorable_Code_Point`, then the marks of a note between two lines, and the blank of braille.
const HIDDEN: [RangeInclusive<char>; 18] = [
    '\u{ad}'..='\u{ad}',
    '\u{34f}'..='\u{34f}',
    '\u{61c}'..='\u{61c}',
    '\u{115f}'..='\u{1160}',
    '\u{17b4}'..='\u{17b5}',
    '\u{180b}'..='\u{180f}',
    '\u{200b}'..='\u{200f}',
    '\u{202a}'..='\u{202e}',
    '\u{2060}'..='\u{206f}',
    '\u{3164}'..='\u{3164}',
    '\u{fe00}'..='\u{fe0f}',
    '\u{feff}'..='\u{feff}',
    '\u{ffa0}'..='\u{ffa0}',
    '\u{fff0}'..='\u{fffb}',
    '\u{1bca0}'..='\u{1bca3}',
    '\u{1d173}'..='\u{1d17a}',
    '\u{e0000}'..='\u{e0fff}',
    '\u{2800}'..='\u{2800}',
];
/// In front of what is signed, it says what for: nobody shows the signature of a file as that of a text. Write your own, the same on
/// both sides.
const TEXT: &[u8] = b"text of my-product v1\n";
const FILE: &[u8] = b"SHA-256 of a file of my-product v1\n";

/// A mail cuts a text in other lines, and changes its spaces: between two words, all of them count as one. Every other character counts.
pub fn text_to_sign(text: &str) -> Vec<u8> {
    let words: Vec<&str> = text.split_whitespace().collect();
    [TEXT, words.join(" ").as_bytes()].concat()
}

/// The SHA-256 stands for the file, which may be larger than the memory.
pub fn file_to_sign(path: &Path) -> Result<Vec<u8>, String> {
    let (_, sha256) = hash_of(path)?;
    Ok([FILE, &sha256].concat())
}

pub fn sign(key: &SecretKey, to_sign: &[u8]) -> Result<[u8; SIGNATURE_BYTES], Box<dyn Error>> {
    Ok(key.sign(to_sign, &fresh_bytes()?)?) // 32 fresh bytes for each signature
}

/// For whoever signs: the words of a text, as they show, say all that its signature covers.
pub fn refuse_an_unclear_text(text: &str) -> Result<(), String> {
    refuse_a_list(text)?;
    refuse_what_is_hidden(text)
}

/// Somebody else may have written the text, so that it shows another price than the one that you sign.
pub fn refuse_what_is_hidden(text: &str) -> Result<(), String> {
    let shown = as_it_is(text);
    if shown == text {
        return Ok(());
    }
    Err(format!(
        "this text has characters that nobody sees, or that turn the others around: {shown}. Write it again without them"
    ))
}

/// The text, with a name in the place of each character that nobody sees, `<U+202E>`.
pub fn as_it_is(text: &str) -> String {
    let mut before = None;
    let shown = |letter: char| {
        let is_hidden = HIDDEN.iter().any(|range| range.contains(&letter));
        let is_seen = before.is_some_and(|before| changes_what_is_seen(before, letter));
        before = Some(letter);
        if is_hidden && !is_seen {
            format!("<U+{:04X}>", u32::from(letter))
        } else {
            letter.to_string()
        }
    };
    text.chars().map(shown).collect()
}

/// Persian and Hindi join or part two letters with them, two pictures joined make a third one, and some ideographs have two forms.
fn changes_what_is_seen(before: char, letter: char) -> bool {
    let is_a_letter_that_joins = matches!(before, '\u{620}'..='\u{1cff}') && !before.is_numeric();
    let is_a_picture = matches!(
        before,
        '\u{2190}'..='\u{27ff}' | '\u{2900}'..='\u{2bff}' | '\u{1f000}'..='\u{1faff}'
    );
    let is_an_ideograph = matches!(
        before,
        '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}'
    );
    match letter {
        '\u{200c}' | '\u{200d}' => is_a_letter_that_joins || is_a_picture || before == '\u{fe0f}',
        '\u{180b}'..='\u{180f}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}' => {
            is_a_letter_that_joins || is_a_picture || is_an_ideograph
        }
        _ => false,
    }
}

/// The signature of a text does not say where its lines end, since a mail moves them. In a list this counts: `5 mg` ends a line, `1 tablet`
/// starts the next one, and the 1 would go from one to the other under a good signature. The same for columns, made with tabs or with spaces.
pub fn refuse_a_list(text: &str) -> Result<(), &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("there is no word in this text");
    }
    let has_lines =
        text.contains(|letter: char| letter.is_control() || LINE_ENDS.contains(&letter));
    // Between two spaces side by side, there is an empty word.
    let has_columns = text.split(char::is_whitespace).any(str::is_empty);
    if has_lines || has_columns {
        return Err(
            "this text has several lines, columns, or two spaces side by side, and its signature would not say where they are: write one line with one space between two words, or put it in a file, and sign the file, or its SHA-256",
        );
    }
    Ok(())
}

/// `signature` is a file that `write_signature` wrote.
pub fn check(key: &PublicKey, signed: &[u8], signature: &Path) -> Result<(), String> {
    let bytes = read_signature(signature)?;
    key.verify(signed, &bytes).map_err(|error| named(signature, &error))
}

/// The same for a text, whose refusal says more: a mail program that makes the quotes prettier is no fraud, and looks like one.
pub fn check_text(key: &PublicKey, text: &str, signature: &Path) -> Result<(), String> {
    let is_whole = read_signature(signature)?.len() == SIGNATURE_BYTES;
    check(key, &text_to_sign(text), signature).map_err(|refusal| {
        if !is_whole {
            return refusal; // the text has nothing to do with it
        }
        format!(
            "{refusal}. Spaces do not count, and every other character does: is the text as it was signed, with its quotes and dashes?"
        )
    })
}

/// A line of 262 digits, that goes in a mail as well as in a file.
pub fn write_signature(path: &Path, signature: &[u8]) -> Result<(), String> {
    let line = format!("{}\n", hex::encode(signature));
    write_new(path, Readers::Everybody, |file| file.write_all(line.as_bytes()))
}

pub fn read_signature(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = bytes_of_digits(&read_small(path, MOST_BYTES_OF_A_LINE)?);
    bytes.ok_or_else(|| named(path, &"this is no signature: a line of 262 digits"))
}
