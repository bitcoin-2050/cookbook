//! The key that signs the backups, and the one that anybody may have to check them.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;

use bitcoin2050_shrincs::{
    FxmssStructure, KeyError, SecretKey, Sha256Engine, TreeShape, generate_keys, wipe,
};

use crate::files::{Readers, named, refuse_if_there, write_new};

const SECRET_KEY_BYTES: usize = 82;
const PUBLIC_KEY_BYTES: u64 = 48;

/// Makes the key that signs, and the one that checks.
pub fn make_key(secret: &Path, public: &Path) -> Result<(), Box<dyn Error>> {
    refuse_if_there(public)?;
    let mut seed = [0; 48];
    getrandom::fill(&mut seed)?;
    let secret_key = generate_keys(&seed, structure_of_keys()?);
    wipe(&mut seed);

    let mut bytes = [0; SECRET_KEY_BYTES];
    secret_key.write_to(&mut bytes);
    let written = write_new(secret, Readers::OwnerOnly, |file| file.write_all(&bytes));
    wipe(&mut bytes);
    written?;
    let bytes = secret_key.public_key().to_bytes();
    let written = write_new(public, Readers::Everybody, |file| file.write_all(&bytes));
    written.map_err(|error| {
        fs::remove_file(secret).ok(); // one without the other is worth nothing
        error.into()
    })
}

/// Any will do: it counts for the short signatures alone, which need a state. None is made here.
fn structure_of_keys() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Unbalanced, 255)
}

pub fn read_secret_key(path: &Path) -> Result<SecretKey, String> {
    let metadata = fs::metadata(path).map_err(|error| named(path, &error))?;
    // Everybody may read this one: the advice below would close it, and it would still sign nothing.
    if metadata.len() == PUBLIC_KEY_BYTES {
        return Err(named(path, &"this is a public key: only the secret one signs"));
    }
    #[cfg(unix)]
    {
        if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o077 != 0 {
            let advice = format!("others can read this key: chmod 600 {}", path.display());
            return Err(named(path, &advice));
        }
    }
    let mut bytes = read(path)?;
    let secret_key = SecretKey::from_bytes(&bytes);
    wipe(&mut bytes);
    let secret_key = secret_key.map_err(|error| named(path, &error))?;
    let structure = structure_of_keys().map_err(|error| named(path, &error))?;
    if !secret_key.is_consistent_with(structure, Sha256Engine::fastest()) {
        return Err(named(path, &"this key is damaged"));
    }
    Ok(secret_key)
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| named(path, &error))
}
