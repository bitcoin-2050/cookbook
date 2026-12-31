//! A file of any size, encrypted piece by piece with ChaCha20-Poly1305 (RFC 8439). A piece that was changed, moved or cut off does not open.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::{self, Read, Write};

use chacha20poly1305::aead::Aead;
use chacha20poly1305::{ChaCha20Poly1305, Nonce};

const PIECE_BYTES: usize = 1 << 20;
const SEAL_BYTES: usize = 16;

/// The cipher must have a key that never served: the pieces are numbered from zero.
pub fn encrypt(
    cipher: &ChaCha20Poly1305,
    source: &mut impl Read,
    target: &mut impl Write,
) -> io::Result<()> {
    for_each_piece(source, PIECE_BYTES, |place, piece| {
        let sealed = cipher.encrypt(&place, piece);
        target.write_all(&sealed.map_err(|_| io::Error::other("this piece cannot be encrypted"))?)
    })
}

pub fn decrypt(
    cipher: &ChaCha20Poly1305,
    source: &mut impl Read,
    target: &mut impl Write,
) -> io::Result<()> {
    for_each_piece(source, PIECE_BYTES + SEAL_BYTES, |place, sealed| {
        let piece = cipher.decrypt(&place, sealed);
        target.write_all(&piece.map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?)
    })
}

/// Gives each piece with its place, that no other has: its number, and whether it is the last. Without this last mark, a file cut between
/// two pieces would look whole.
fn for_each_piece(
    source: &mut impl Read,
    piece_bytes: usize,
    mut work: impl FnMut(Nonce, &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut number = 0_u64;
    let mut piece = next_piece(source, piece_bytes)?;
    loop {
        let next = next_piece(source, piece_bytes)?;
        let mut place = Nonce::default();
        place[0] = u8::from(next.is_empty());
        place[4..].copy_from_slice(&number.to_be_bytes());
        work(place, &piece)?;
        if next.is_empty() {
            return Ok(());
        }
        (piece, number) = (next, number + 1);
    }
}

fn next_piece(source: &mut impl Read, piece_bytes: usize) -> io::Result<Vec<u8>> {
    let mut piece = Vec::new();
    source.take(piece_bytes as u64).read_to_end(&mut piece)?;
    Ok(piece)
}
