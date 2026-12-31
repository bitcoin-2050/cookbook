//! The keys: made once, kept in two files, each a line of hexadecimal, and read back. The line of the secret one starts with the word `secret`, and ends
//! with the SHA-256 of its digits: whoever reads it knows that it is as it was written.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;

use bitcoin2050_p521_schnorr::{PublicKey, SECRET_KEY_BYTES, SecretKey, wipe};
use bitcoin2050_primitives::{Sha256, hex};

use crate::files::{
    Held, Readers, named, read, read_small, refuse_if_held, refuse_if_others_read, refuse_if_there,
    write_and_hold, write_new,
};

/// In front of the digits of a secret key. Both keys have 132 of them, and half of the public ones would do as a secret: the program would sign
/// with a key that everybody knows.
const SECRET: &[u8] = b"secret ";
/// A key, a signature or a promise comes from somebody else, as a line of digits: a film of ten gigabytes in its place is not read whole. This leaves room
/// for the ends of lines and the spaces that a mail adds.
pub const MOST_BYTES_OF_A_LINE: usize = 4_096;
const NO_SECRET_KEY: &str = "this is no secret key: the word `secret`, then 132 digits";
const KEY: &str = "key";
const HALF_A_KEY: &str = "Its public key cannot be made from it: take another name, or delete this file if it never signed anything";

/// Makes a key: `secret`, that only its owner reads, and `public`, to give to everybody. Neither is ever written over another file. If the power
/// went off between the two, the public one is made from the secret one that is there.
pub fn make_keys(secret: &Path, public: &Path) -> Result<(), Box<dyn Error>> {
    if refuse_if_there(secret).is_err() && refuse_if_there(public).is_ok() {
        refuse_if_held(secret)?; // another program makes this pair now
        let key = read_secret_key(secret).map_err(|error| format!("{error}. {HALF_A_KEY}"))?;
        return Ok(write_public_key(public, key.public_key())?);
    }
    refuse_if_there(secret)?;
    refuse_if_there(public)?;
    let key = random_key()?;
    // We hold it until the public one is there: nobody takes it for the half of a pair that a power cut left.
    let held = write_secret_key(secret, &key)?;
    let written = write_public_key(public, key.public_key());
    drop(held);
    // `Ana.key` and `ana.key` are one file on many disks. Then nothing was written over, and this new key goes. In any other case it stays: a secret
    // key is never erased.
    if written.is_err()
        && read_secret_key(public).is_ok_and(|same| same.public_key() == key.public_key())
    {
        fs::remove_file(secret).map_err(|error| named(secret, &error))?;
    }
    Ok(written?)
}

pub fn random_key() -> Result<SecretKey, Box<dyn Error>> {
    let mut bytes: [u8; SECRET_KEY_BYTES] = fresh_bytes()?;
    bytes[0] &= 1; // a key has 521 bits: only the lowest bit of the first byte counts
    let key = SecretKey::from_bytes(&bytes);
    wipe(&mut bytes);
    Ok(key?)
}

/// From the generator of your system.
pub fn fresh_bytes<const COUNT: usize>() -> Result<[u8; COUNT], getrandom::Error> {
    let mut bytes = [0; COUNT];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

/// No other program takes this file for one half made as long as you keep what this gives.
pub fn write_secret_key(path: &Path, key: &SecretKey) -> Result<Held, String> {
    let mut bytes = [0; SECRET_KEY_BYTES];
    key.write_to(&mut bytes).map_err(|error| named(path, &error))?;
    let written = write_secret(path, &bytes);
    wipe(&mut bytes);
    written
}

/// Writes a line that only its owner reads: the word `secret`, the digits of these bytes, then the SHA-256 of these digits.
pub fn write_secret(path: &Path, bytes: &[u8]) -> Result<Held, String> {
    let mut digits = hex::encode(bytes).into_bytes();
    let check = hex::encode(&Sha256::digest(&digits));
    let mut line = [SECRET, &digits, b" ", check.as_bytes(), b"\n"].concat();
    wipe(&mut digits);
    let written = write_and_hold(path, Readers::OwnerOnly, |file| file.write_all(&line));
    wipe(&mut line);
    written
}

pub fn write_public_key(path: &Path, key: &PublicKey) -> Result<(), String> {
    let line = format!("{}\n", hex::encode(&key.to_bytes()));
    write_new(path, Readers::Everybody, |file| file.write_all(line.as_bytes()))
}

pub fn read_secret_key(path: &Path) -> Result<SecretKey, String> {
    let mut bytes = read_secret(path, KEY)?;
    let key = SecretKey::from_bytes(&bytes);
    wipe(&mut bytes);
    key.map_err(|error| named(path, &error))
}

/// The bytes that `write_secret` wrote, if not one of them has changed: any other ones would make another key, that nobody knows, and no program would
/// see it. `what` is for the refusal. Wipe them once they have served.
pub fn read_secret(path: &Path, what: &str) -> Result<Vec<u8>, String> {
    let mut line = read(path)?;
    let not_whole = || format!("this {what} is not whole");
    let secret = if let Some(written) = line.strip_prefix(SECRET) {
        whole_secret(written).ok_or_else(not_whole)
    } else if bytes_of_digits(&line).is_some_and(|key| PublicKey::from_bytes(&key).is_ok()) {
        Err("this is a public key: only the secret one signs".to_owned())
    } else {
        Err(if what == KEY { NO_SECRET_KEY.to_owned() } else { not_whole() })
    };
    wipe(&mut line);
    let mut secret = secret.map_err(|error| named(path, &error))?;
    if let Err(refusal) = refuse_if_others_read(path, what) {
        wipe(&mut secret);
        return Err(refusal);
    }
    Ok(secret)
}

fn whole_secret(written: &[u8]) -> Option<Vec<u8>> {
    let (digits, check) = str::from_utf8(written).ok()?.trim_end().split_once(' ')?;
    let is_whole = hex::encode(&Sha256::digest(digits.as_bytes())) == check;
    if is_whole { hex::decode(digits).ok() } else { None }
}

pub fn read_public_key(path: &Path) -> Result<PublicKey, String> {
    let mut line = read_small(path, MOST_BYTES_OF_A_LINE)?;
    if line.starts_with(SECRET) {
        wipe(&mut line);
        return Err(named(
            path,
            &"this is a secret key: keep it for yourself, and give the public one",
        ));
    }
    let bytes = bytes_of_digits(&line);
    let bytes = bytes.ok_or_else(|| named(path, &"this is no key: a line of 132 digits"))?;
    if bytes.iter().all(|byte| *byte == 0) {
        // It is a point of the curve, whose secret nobody knows.
        return Err(named(path, &"these are zeros: this key was never written"));
    }
    PublicKey::from_bytes(&bytes).map_err(|error| named(path, &error))
}

/// Many of these files travel by mail, where a long line is cut in several: spaces and ends of lines count for nothing.
pub fn bytes_of_digits(text: &[u8]) -> Option<Vec<u8>> {
    let digits: String = str::from_utf8(text).ok()?.split_whitespace().collect();
    hex::decode(&digits).ok()
}

/// The bytes that `hex::encode` wrote. What is signed has one way to be written: with capital letters or a space at the end, one token would have
/// a thousand names.
pub fn from_digits(digits: &str) -> Option<Vec<u8>> {
    hex::decode(digits).ok().filter(|bytes| hex::encode(bytes) == digits)
}
