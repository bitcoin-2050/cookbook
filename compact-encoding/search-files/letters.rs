//! The letters of a text, a piece of the file in memory at a time: a folder may hold the image of a whole disk.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::{self, ErrorKind, Read};

const PIECE_BYTES: usize = 1 << 16;
/// What the Notepad of Windows writes before a text in "Unicode", and many of its exports: UTF-16, the small byte first or last.
const SMALL_FIRST: [u8; 2] = [0xff, 0xfe];
const SMALL_LAST: [u8; 2] = [0xfe, 0xff];

/// Calls `found` with each letter of a text in UTF-8 or in UTF-16. An error of the kind `InvalidData` for anything else: a picture, a file of
/// zeros. It is known at the first bytes most of the time, and what was found before is worth nothing.
pub fn for_each_letter(mut source: impl Read, mut found: impl FnMut(char)) -> io::Result<()> {
    let mut start = [0; 2];
    let start_bytes = fill(&mut source, &mut start)?;
    match start {
        SMALL_FIRST => in_utf16(source, u16::from_le_bytes, found),
        SMALL_LAST => in_utf16(source, u16::from_be_bytes, found),
        _ => in_utf8(start[..start_bytes].chain(source), &mut found),
    }
}

fn in_utf8(mut source: impl Read, found: &mut impl FnMut(char)) -> io::Result<()> {
    let mut piece = vec![0; PIECE_BYTES];
    let mut held = 0; // the start of a letter that the last piece cut
    loop {
        let size = held + fill(&mut source, &mut piece[held..])?;
        let is_the_last = size < PIECE_BYTES;
        let whole = match str::from_utf8(&piece[..size]) {
            Ok(text) => text.len(),
            Err(error) if error.error_len().is_none() && !is_the_last => error.valid_up_to(),
            Err(_) => return Err(not_a_text()),
        };
        let text = str::from_utf8(&piece[..whole]).map_err(|_| not_a_text())?;
        // No text has a zero in it. One in UTF-16 without its mark has many: better say that it was not read than take its letters one by one.
        if text.contains('\0') {
            return Err(not_a_text());
        }
        text.chars().for_each(&mut *found);
        if is_the_last {
            return Ok(());
        }
        piece.copy_within(whole..size, 0);
        held = size - whole;
    }
}

fn in_utf16(
    mut source: impl Read,
    number_of: fn([u8; 2]) -> u16,
    mut found: impl FnMut(char),
) -> io::Result<()> {
    let mut piece = vec![0; PIECE_BYTES];
    let mut first_half = None; // of a letter on two numbers, that the last piece cut
    loop {
        let count = fill(&mut source, &mut piece)?;
        let (pairs, rest) = piece[..count].as_chunks();
        if !rest.is_empty() {
            return Err(not_a_text());
        }
        let numbers =
            first_half.take().into_iter().chain(pairs.iter().map(|pair| number_of(*pair)));
        let mut letters = char::decode_utf16(numbers).peekable();
        while let Some(letter) = letters.next() {
            match letter {
                Ok('\0') => return Err(not_a_text()),
                Ok(letter) => found(letter),
                // A half letter is an error, but for the very last one of a piece, which the next piece completes.
                Err(half) if letters.peek().is_none() && count == PIECE_BYTES => {
                    first_half = Some(half.unpaired_surrogate());
                }
                Err(_) => return Err(not_a_text()),
            }
        }
        if count < PIECE_BYTES {
            return Ok(());
        }
    }
}

/// As many bytes as there are, up to the size of `piece`.
fn fill(source: &mut impl Read, piece: &mut [u8]) -> io::Result<usize> {
    let mut held = 0;
    while held < piece.len() {
        match source.read(&mut piece[held..]) {
            Ok(0) => break,
            Ok(count) => held += count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(held)
}

fn not_a_text() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "this is not a text in UTF-8, nor in UTF-16")
}
