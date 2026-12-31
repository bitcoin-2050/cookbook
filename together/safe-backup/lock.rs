//! For a copy that goes on the disk of somebody else: what they keep, they cannot read.
//!
//! Each backup has a key of its own, made from yours and from 32 bytes at random that it starts with (HKDF, RFC 5869). It is sealed in pieces
//! by `sealed.rs`, with ChaCha20-Poly1305. That nothing was cut from the end is for the signature of the whole file to say.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::Display;
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use bitcoin2050_primitives::hex;
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::files::{Readers, write_new};
use crate::sealed::{
    ADDED_BYTES, Archive, Direction, KEY_BYTES, Nowhere, PairingKey, Saved, Sealer,
};

const SALT_BYTES: usize = 32;
const PURPOSE: &[u8] = b"safe-backup v2, the lock of one backup";
const PIECE_BYTES: usize = 64 * 1024;
const PIECES_PER_KEY: u32 = 224;

/// The key that opens your backups. It is not the one that signs them: a copy at home needs none.
pub struct LockKey(Zeroizing<[u8; KEY_BYTES]>);

impl LockKey {
    /// Makes a key in a file that you alone can read, and never over another one.
    pub fn new_file(path: &Path) -> Result<(), String> {
        let mut key = Zeroizing::new([0; KEY_BYTES]);
        getrandom::fill(key.as_mut_slice()).map_err(|error| error.to_string())?;
        let line = Zeroizing::new(format!("{}\n", hex::encode(key.as_slice())));
        write_new(path, Readers::OwnerOnly, |file| file.write_all(line.as_bytes()))
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        #[cfg(unix)]
        {
            let metadata = fs::metadata(path).map_err(|error| in_file(path, &error))?;
            if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o077 != 0 {
                let advice = format!("others can read this key: chmod 600 {}", path.display());
                return Err(in_file(path, &advice));
            }
        }
        let line = Zeroizing::new(fs::read_to_string(path).map_err(|error| in_file(path, &error))?);
        let bytes = hex::decode(line.trim()).map_err(|error| in_file(path, &error))?;
        let bytes = Zeroizing::new(bytes);
        let key = bytes.as_slice().try_into().map_err(|_| in_file(path, &"this is no lock"))?;
        Ok(Self(Zeroizing::new(key)))
    }

    /// The first key of the backup that starts with this salt.
    fn for_backup(&self, salt: &[u8; SALT_BYTES]) -> io::Result<Saved> {
        let mut key = Zeroizing::new([0; KEY_BYTES]);
        let derived = Hkdf::<Sha256>::new(Some(salt), self.0.as_slice())
            .expand(PURPOSE, key.as_mut_slice())
            .ok()
            .and_then(|()| PairingKey::new(key.as_slice()).ok());
        let start = derived.and_then(|key| key.start(Direction::FromDevice, PIECES_PER_KEY));
        start.ok_or_else(|| io::Error::other("no key comes out of this lock"))
    }
}

/// Seals what is written to it, a piece at a time.
pub struct LockedWriter<Output> {
    output: Output,
    sealer: Sealer<Nowhere>,
    piece: Vec<u8>,
}

impl<Output: Write> LockedWriter<Output> {
    pub fn new(mut output: Output, lock: &LockKey) -> io::Result<Self> {
        let mut salt = [0; SALT_BYTES];
        getrandom::fill(&mut salt).map_err(io::Error::other)?;
        output.write_all(&salt)?;
        let sealer = Sealer::new(lock.for_backup(&salt)?, Nowhere);
        Ok(Self { output, sealer, piece: Vec::with_capacity(PIECE_BYTES) })
    }

    fn seal_piece(&mut self) -> io::Result<()> {
        let sealed = self.sealer.seal(&self.piece).map_err(io::Error::other)?;
        self.piece.clear();
        self.output.write_all(&sealed)
    }

    /// Without it, the last piece is missing.
    pub fn finish(mut self) -> io::Result<Output> {
        if !self.piece.is_empty() {
            self.seal_piece()?;
        }
        Ok(self.output)
    }
}

impl<Output: Write> Write for LockedWriter<Output> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = bytes.len().min(PIECE_BYTES - self.piece.len());
        self.piece.extend_from_slice(&bytes[..count]);
        if self.piece.len() == PIECE_BYTES {
            self.seal_piece()?;
        }
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}

/// Opens what a `LockedWriter` wrote.
pub struct LockedReader<Input> {
    input: Input,
    archive: Archive,
    next_number: u32,
    piece: io::Cursor<Vec<u8>>,
}

impl<Input: Read> LockedReader<Input> {
    pub fn new(mut input: Input, lock: &LockKey) -> io::Result<Self> {
        let mut salt = [0; SALT_BYTES];
        input.read_exact(&mut salt)?;
        let archive = Archive::new(lock.for_backup(&salt)?);
        Ok(Self { input, archive, next_number: 0, piece: io::Cursor::default() })
    }

    /// Whether there was one more.
    fn open_piece(&mut self) -> io::Result<bool> {
        let mut sealed = Vec::with_capacity(PIECE_BYTES + ADDED_BYTES);
        let most_bytes = (PIECE_BYTES + ADDED_BYTES) as u64;
        self.input.by_ref().take(most_bytes).read_to_end(&mut sealed)?;
        if sealed.is_empty() {
            return Ok(false);
        }
        let opened = self.archive.open(&sealed);
        let (number, piece) =
            opened.map_err(|_| io::Error::other("this lock does not open this backup"))?;
        if number != self.next_number {
            return Err(io::Error::other("the pieces of this backup are not in order"));
        }
        self.next_number += 1;
        self.piece = io::Cursor::new(piece);
        Ok(true)
    }
}

impl<Input: Read> Read for LockedReader<Input> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        loop {
            let count = self.piece.read(bytes)?;
            if count > 0 || bytes.is_empty() || !self.open_piece()? {
                return Ok(count);
            }
        }
    }
}

fn in_file(path: &Path, error: &dyn Display) -> String {
    format!("{}: {error}", path.display())
}
