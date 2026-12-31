//! A secret for the fingerprints of the events. Without one, whoever copies the folder tries every number of an order or of a meter, ten million in a
//! second, and sees which ones are there.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use bitcoin2050_primitives::{HmacSha256, hex};

use crate::new_file::{NewFile, refuse_if_others_read};
use crate::things::Key;

/// 256 bits: nobody finds it by trying.
const SECRET_BYTES: usize = 32;
const WHAT_THE_MARK_SAYS: &[u8] = b"this folder was made with this secret";

pub struct Secret([u8; SECRET_BYTES]);

impl Secret {
    /// In a new file, for your account alone. One that is there already is read: two folders may have the same.
    pub fn make_or_read(file: &Path) -> Result<Self, String> {
        let mut secret = [0; SECRET_BYTES];
        getrandom::fill(&mut secret).map_err(|_| "the system gives no random numbers")?;
        match write_new(file, &format!("{}\n", hex::encode(&secret))) {
            Ok(()) => Ok(Self(secret)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Self::read(file),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn read(file: &Path) -> Result<Self, String> {
        let named = |reason: &str| format!("{}: {reason}", file.display());
        let text = fs::read_to_string(file).map_err(|error| named(&error.to_string()))?;
        let secret = hex::decode(text.trim()).ok().and_then(|bytes| bytes.try_into().ok());
        let secret = secret.ok_or_else(|| {
            named("this is no secret, which has 64 letters and digits. Put your copy of it back")
        })?;
        refuse_if_others_read(file, "secret").map_err(|error| error.to_string())?;
        Ok(Self(secret))
    }

    pub fn key_of(&self, event: &[u8]) -> Key {
        Key { txid: HmacSha256::digest(&self.0, event), output_index: 0 }
    }

    /// What the folder keeps, to know its secret again. The secret does not come out of it.
    pub fn mark(&self) -> Vec<u8> {
        HmacSha256::digest(&self.0, WHAT_THE_MARK_SAYS).to_vec()
    }
}

/// Whole, or not at all: half of a secret would be no secret at the next start, and there is no copy of it yet.
fn write_new(path: &Path, text: &str) -> io::Result<()> {
    let mut file = NewFile::create_private(path)?;
    file.write_all(text.as_bytes())?;
    file.keep()
}
