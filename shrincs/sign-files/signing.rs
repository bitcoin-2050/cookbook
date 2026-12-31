//! Signs a file of any size, and checks it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::Write;
use std::path::Path;

use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

use crate::files::{Readers, hash_of, read_small, write_new};
use crate::keys::{SIGNATURE_BYTES, refusal};

/// Says what these signatures are for: one made here is good for nothing elsewhere. Write your own, the same on both sides.
const CONTEXT: &[u8] = b"SHA-256 of a file of my-product v1";

/// Writes the signature in a file of its own, 5,777 bytes.
pub fn sign(secret_key: &SecretKey, file: &Path, signature: &Path) -> Result<(), Box<dyn Error>> {
    // The SHA-256 stands for the file, which may be larger than the memory.
    let (_, sha256) = hash_of(file)?;
    let made = sign_stateless(&sha256, CONTEXT, secret_key, None)?;
    write_new(signature, Readers::Everybody, |file| file.write_all(made.as_bytes()))?;
    Ok(())
}

/// `public_key` is the 48 bytes that you gave: in your program, or in a file.
pub fn check(public_key: &[u8], file: &Path, signature: &Path) -> Result<(), String> {
    let (_, sha256) = hash_of(file)?;
    let read = read_small(signature, SIGNATURE_BYTES)?;
    let verified = verify(&sha256, &read, CONTEXT, public_key);
    verified.map(|_| ()).map_err(|error| refusal(&error, file, signature))
}
