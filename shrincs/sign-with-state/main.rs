//! Makes short signatures, from 548 bytes: each uses up a number of the key, and a state on the disk says which are used.
//!
//! `sign-with-state keygen <new folder>`: a secret key, its public key and its state, made together
//! `sign-with-state sign <folder> <file> <signature> [most bytes]`: in this size, or nothing
//! `sign-with-state verify <public key> <file> <signature>`

use std::error::Error;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use bitcoin2050_shrincs::{FxmssStructure, KeyError, SignatureKind, TreeShape, verify};

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_folder.rs"]
mod key_folder;
#[path = "../shared/keys.rs"]
mod keys;
use counted::counted;

use files::{Readers, hash_of, read_small, write_new};
use key_folder::{KeyFolder, Kind, counts_of_this_account};
use keys::{SIGNATURE_BYTES, read_public_key, refusal};

/// Ties a signature to this use of the key: what is signed here is good for nothing elsewhere. Write your own.
const CONTEXT: &[u8] = b"SHA-256 of a certificate of my-workshop v1";
/// 256 short signatures: the first has 548 bytes, and each next one about 16 more.
const TREE_DEPTH: u8 = 255;
/// How long to wait for another program that signs with the same key.
const PATIENCE: Duration = Duration::from_secs(10);
const USAGE: &str = "usage: sign-with-state keygen <new folder>
       sign-with-state sign <folder> <file> <signature> [most bytes]
       sign-with-state verify <public key> <file> <signature>";

fn main() -> ExitCode {
    command::answer(|arguments| run(arguments, counts_of_this_account))
}

/// `KeyFolder` makes the key with it, and reads the key back with it.
fn structure() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Unbalanced, TREE_DEPTH)
}

/// `counts` says where this account counts its signatures, and makes that place on Windows: only a key that is made or that signs asks for it.
fn run(
    arguments: &[OsString],
    counts: impl Fn() -> Result<PathBuf, String>,
) -> Result<String, Box<dyn Error>> {
    let paths: Vec<&Path> = arguments.iter().skip(1).map(Path::new).collect();
    match (arguments.first().and_then(|verb| verb.to_str()), paths.as_slice()) {
        (Some("keygen"), &[folder]) => {
            KeyFolder::create(folder, &counts()?, structure()?)?;
            Ok(format!(
                "{}: a key and its state, to keep together and never copy",
                folder.display()
            ))
        }
        (Some("sign"), &[folder, file, signature]) => {
            sign(folder, &counts()?, file, signature, SIGNATURE_BYTES)
        }
        (Some("sign"), &[folder, file, signature, most_bytes]) => {
            let most_bytes = most_bytes.to_str().and_then(|number| number.parse().ok());
            let most_bytes =
                most_bytes.ok_or("the size is a number of bytes: 2953 for a square code")?;
            sign(folder, &counts()?, file, signature, most_bytes)
        }
        (Some("verify"), &[public, file, signature]) => {
            let public_key = read_public_key(public)?;
            let (_, sha256) = hash_of(file)?;
            let read = read_small(signature, SIGNATURE_BYTES)?;
            let verified = verify(&sha256, &read, CONTEXT, &public_key)
                .map_err(|error| refusal(&error, file, signature))?;
            let made = match verified.kind {
                SignatureKind::Stateful { .. } => "made with a state",
                SignatureKind::Stateless => "made without a state",
            };
            Ok(format!("{}: a good signature, {made}", file.display()))
        }
        _ => Err(USAGE.into()),
    }
}

fn sign(
    folder: &Path,
    counts: &Path,
    file: &Path,
    signature: &Path,
    most_bytes: usize,
) -> Result<String, Box<dyn Error>> {
    let (_, sha256) = hash_of(file)?;
    let mut key = KeyFolder::open(folder, counts, structure()?, PATIENCE)?;
    let mut signed = None;
    // The place first: a number is used up as soon as it signs, and a name already taken would waste it.
    write_new(signature, Readers::Everybody, |file| {
        let made = key.sign_within(most_bytes, &sha256, CONTEXT);
        let (made, kind) = made.map_err(|error| io::Error::other(error.to_string()))?;
        file.write_all(&made)?;
        signed = Some((made.len(), kind));
        Ok(())
    })?;
    let (size, kind) = signed.ok_or("nothing was signed")?;
    let signed = format!("{}: {size} bytes", signature.display());
    Ok(match kind {
        Kind::Short { left } => format!("{signed}, {} left", counted(left, "short signature")),
        Kind::Long(why) => format!("{signed}, a long signature: {why}"),
    })
}

#[cfg(test)]
mod tests;
