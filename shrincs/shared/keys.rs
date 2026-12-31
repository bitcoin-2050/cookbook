//! The keys: made once, kept in two files, read back and checked.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;

use bitcoin2050_shrincs::{
    FxmssStructure, KeyError, PublicKey, SecretKey, Sha256Engine, Signer, TreeShape, VerifyError,
    generate_keys, wipe,
};

use crate::files::{Readers, named, read, read_small, refuse_if_others_read, write_new};

const SEED_BYTES: usize = 48;
const SECRET_KEY_BYTES: usize = 82;
const DAMAGED: &str = "this key is damaged";
pub const PUBLIC_KEY_BYTES: usize = 48;
/// The longest signature: one made without a state.
pub const SIGNATURE_BYTES: usize = 5_777;

/// Makes a key: `secret`, that only its owner reads, and `public`, to give to everybody. Neither is ever written over another file.
pub fn make_keys(secret: &Path, public: &Path) -> Result<(), Box<dyn Error>> {
    let mut seed = [0; SEED_BYTES];
    getrandom::fill(&mut seed)?;
    let secret_key = generate_keys(&seed, structure_of_keys()?);
    wipe(&mut seed);

    write_secret_key(secret, &secret_key)?;
    if let Err(refusal) = write_public_key(public, &secret_key) {
        // `Ana.key` and `ana.key` are one file on many disks: then nothing was written over, and this new key goes.
        fs::remove_file(secret).map_err(|error| named(secret, &error))?;
        return Err(refusal.into());
    }
    Ok(())
}

/// The same, for the verb `keygen` of a program: says where each one goes.
pub fn keygen(secret: &Path, public: &Path) -> Result<String, Box<dyn Error>> {
    make_keys(secret, public)?;
    let (secret, public) = (secret.display(), public.display());
    Ok(format!("{secret}: keep it for yourself\n{public}: give it to those who verify"))
}

/// The structure of the keys that `make_keys` makes. It only matters to the short signatures, which need a state: these programs make none with
/// such a key.
pub fn structure_of_keys() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Unbalanced, 255)
}

pub fn write_secret_key(path: &Path, secret_key: &SecretKey) -> Result<(), String> {
    let mut bytes = [0; SECRET_KEY_BYTES];
    secret_key.write_to(&mut bytes);
    let written = write_new(path, Readers::OwnerOnly, |file| file.write_all(&bytes));
    wipe(&mut bytes);
    written
}

pub fn write_public_key(path: &Path, secret_key: &SecretKey) -> Result<(), String> {
    let bytes = secret_key.public_key().to_bytes();
    write_new(path, Readers::Everybody, |file| file.write_all(&bytes))
}

/// As much work as making the key: once, when your program starts. `structure` is that of your keys: one bit changed in the file can say another
/// one, that would take hours to check.
pub fn read_secret_key(path: &Path, structure: FxmssStructure) -> Result<SecretKey, String> {
    let secret_key = read_unchecked(path, structure)?;
    if !secret_key.is_consistent_with(structure, Sha256Engine::fastest()) {
        return Err(named(path, &DAMAGED));
    }
    Ok(secret_key)
}

/// The same key, for the short signatures. The work of the check is kept, the tree of the key: each signature then takes microseconds.
pub fn read_signer(path: &Path, structure: FxmssStructure) -> Result<Signer, String> {
    Signer::new(read_unchecked(path, structure)?).map_err(|_| named(path, &DAMAGED))
}

/// The key of the file, that may still have a wrong bit.
fn read_unchecked(path: &Path, structure: FxmssStructure) -> Result<SecretKey, String> {
    // Everybody may read that one: before anything is said of its rights.
    if fs::metadata(path).is_ok_and(|file| file.len() == PUBLIC_KEY_BYTES as u64) {
        return Err(named(path, &"this is a public key: only the secret one signs"));
    }
    refuse_if_others_read(path, "key")?;
    let mut bytes = read(path)?;
    let secret_key = SecretKey::from_bytes(&bytes);
    wipe(&mut bytes);
    let secret_key = secret_key.map_err(|error| named(path, &error))?;
    if secret_key.structure() != structure {
        return Err(named(path, &"this key is damaged, or was made for another program"));
    }
    Ok(secret_key)
}

pub fn read_public_key(path: &Path) -> Result<[u8; PUBLIC_KEY_BYTES], String> {
    let public_key = PublicKey::from_bytes(&read_small(path, PUBLIC_KEY_BYTES)?);
    public_key.map(|key| key.to_bytes()).map_err(|error| named(path, &error.explanation()))
}

/// Why a signature is refused, and which file to look at: one that was cut says nothing of the file that it signs.
pub fn refusal(error: &VerifyError, file: &Path, signature: &Path) -> String {
    let wrong = if matches!(error, VerifyError::Malformed(_)) { signature } else { file };
    named(wrong, &error.explanation())
}
