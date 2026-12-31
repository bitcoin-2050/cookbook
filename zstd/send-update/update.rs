//! Updates that hold what changed between two versions, signed by who makes them. The signature rests on SHA-256 alone: it is made to hold
//! against a quantum computer too.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;

use bitcoin2050_primitives::Sha256;
use bitcoin2050_shrincs::{
    FxmssStructure, KeyError, PublicKey, SecretKey, Sha256Engine, TreeShape, generate_keys,
    sign_stateless, verify, wipe,
};
use bitcoin2050_zstd::{
    CompressionLevel, CompressionParameters, DecodeError, DecoderLimits, compress_against,
    decompress_against,
};

use crate::new_file::{NewFile, named, refuse_if_others_read};

/// An update is made once and sent to everybody: it may take its time.
const UPDATE_LEVEL: i32 = 19;
/// The largest version, a gigabyte. Both versions are in memory together.
const MAX_VERSION_BYTES: u64 = 1 << 30;
/// What the signature is for, so that nothing else that this key signs is taken for an update. The program that makes the updates and the one that
/// takes them have the same: the command `send-update` signs for this one.
const PURPOSE: &[u8] = b"send-update v3";
const NUMBER_BYTES: usize = 4;
const HASH_BYTES: usize = 32;
/// Before the signature: the number of the new version, and the SHA-256 of both.
const HEAD_BYTES: usize = NUMBER_BYTES + 2 * HASH_BYTES;
const SIGNATURE_BYTES: usize = 5_777;
const SEED_BYTES: usize = 48;
const SECRET_KEY_BYTES: usize = 82;

/// A version of your program, and its number, that goes up each time: 1, 2, 3.
pub struct Version<Content> {
    pub number: u32,
    pub content: Content,
}

/// What `newer` is, a signature, and what changed since `older`.
pub fn make(
    older: &[u8],
    newer: &Version<&[u8]>,
    key: &SecretKey,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let Version { number, content: newer } = *newer;
    if newer.len() as u64 > MAX_VERSION_BYTES {
        let bytes = newer.len();
        return Err(format!("a version of {bytes} bytes, {MAX_VERSION_BYTES} at most").into());
    }
    let parameters = CompressionParameters::new(CompressionLevel::new(UPDATE_LEVEL)?);
    let changes = compress_against(newer, older, &parameters);
    let head = [&number.to_be_bytes()[..], &Sha256::digest(older), &Sha256::digest(newer)].concat();

    let mut fresh = [0; 16];
    getrandom::fill(&mut fresh)?;
    let signature = sign_stateless(&[&head[..], &changes].concat(), PURPOSE, key, Some(&fresh))?;
    let update = [&head[..], signature.as_bytes(), &changes].concat();
    // Better to know it here than from those who receive it.
    let older =
        Version { number: number.checked_sub(1).ok_or("the first number is 1")?, content: older };
    if apply(&older, &update, &key.public_key())?.content != newer {
        return Err("this update does not give the new version".into());
    }
    Ok(update)
}

/// Gives the new version. The signature comes first: nothing of a stranger is even opened.
pub fn apply(
    older: &Version<&[u8]>,
    update: &[u8],
    key: &PublicKey,
) -> Result<Version<Vec<u8>>, Box<dyn Error>> {
    let not_an_update = "this is not an update";
    let (head, rest) = update.split_first_chunk::<HEAD_BYTES>().ok_or(not_an_update)?;
    let (signature, changes) = rest.split_first_chunk::<SIGNATURE_BYTES>().ok_or(not_an_update)?;
    verify(&[head, changes].concat(), signature, PURPOSE, &key.to_bytes())
        .map_err(|_| "this update was changed, or somebody else made it")?;

    // One of yours that is old is as well signed as the last: it would bring back the hole that you have closed since.
    let (number, versions) = head.split_first_chunk().ok_or(not_an_update)?;
    let (number, own) = (u32::from_be_bytes(*number), older.number);
    if number <= own {
        return Err(
            format!("this update gives version {number}, and you have version {own}").into()
        );
    }
    let (from, to) = versions.split_at(HASH_BYTES);
    let older = older.content;
    if from != Sha256::digest(older) {
        return Err("this update is for another version than yours".into());
    }
    // The changes point anywhere in the whole new version. `for_output` stops at the 128 MB that the `zstd` program accepts for a file of a stranger.
    let limits = DecoderLimits::new(MAX_VERSION_BYTES, MAX_VERSION_BYTES);
    let newer = decompress_against(changes, older, &limits).map_err(|error| match error {
        DecodeError::Limit(_) => format!("the new version is too large: {error}"),
        _ => format!("this update does not open: {error}"),
    })?;
    if to != Sha256::digest(&newer) {
        return Err("this update does not give the version that it announces".into());
    }
    Ok(Version { number, content: newer })
}

/// Makes the two keys: the secret one stays with you, the public one goes in your program. It never writes over a file.
pub fn new_keys(secret: &Path, public: &Path) -> Result<(), Box<dyn Error>> {
    let key = random_key()?;
    let (mut secret, mut public) = (NewFile::create_private(secret)?, NewFile::create(public)?);
    let mut bytes = [0; SECRET_KEY_BYTES];
    key.write_to(&mut bytes);
    let written = secret.write_all(&bytes);
    wipe(&mut bytes);
    written?;
    public.write_all(&key.public_key().to_bytes())?;
    secret.keep()?;
    Ok(public.keep()?)
}

pub fn random_key() -> Result<SecretKey, Box<dyn Error>> {
    let mut seed = [0; SEED_BYTES];
    getrandom::fill(&mut seed)?;
    let key = generate_keys(&seed, structure_of_keys()?);
    wipe(&mut seed);
    Ok(key)
}

/// It counts for the short signatures alone, which need a state. None is made here.
fn structure_of_keys() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Unbalanced, 255)
}

pub fn read_secret_key(path: &Path) -> Result<SecretKey, Box<dyn Error>> {
    let mut bytes = fs::read(path).map_err(|error| named(path, &error))?;
    let key = SecretKey::from_bytes(&bytes);
    wipe(&mut bytes);
    let key = key.map_err(|error| format!("{}: {error}", path.display()))?;
    if !key.is_consistent_with(structure_of_keys()?, Sha256Engine::fastest()) {
        return Err(format!("{}: this key is damaged", path.display()).into());
    }
    refuse_if_others_read(path, "key")?;
    Ok(key)
}

pub fn read_public_key(path: &Path) -> Result<PublicKey, Box<dyn Error>> {
    let bytes = fs::read(path).map_err(|error| named(path, &error))?;
    Ok(PublicKey::from_bytes(&bytes).map_err(|error| format!("{}: {error}", path.display()))?)
}
