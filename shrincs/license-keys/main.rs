//! Makes license keys: a text that your customer pastes, and that your program checks without a network.
//!
//! `license-keys new-shop <new folder>`: the key of the shop, its state, and `key.public`, to put in your program
//! `license-keys issue <folder> <text>`: prints a license, for "Ana Silva, 5 seats, until 2027-12-31" for instance
//! `license-keys check <public key> <file>`: prints the text of a license, once its signature is good

use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use bitcoin2050_shrincs::{FxmssStructure, KeyError, TreeShape};

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_folder.rs"]
mod key_folder;
#[path = "../shared/keys.rs"]
mod keys;
mod license;

use files::read_small;
use key_folder::{KeyFolder, Kind, counts_of_this_account};
use keys::read_public_key;
use license::{CONTEXT, check, refuse_a_text_that_would_change, written};

/// 2^10 licenses of the same size: 1,024. A depth of 12 gives 4,096, and takes four times as long to sign.
const TREE_DEPTH: u8 = 10;
/// How long to wait for another program that signs with the same key.
const PATIENCE: Duration = Duration::from_secs(10);
/// A license has 12,000 at most, and a mail around it some more. A film in its place is not read whole.
const MOST_PASTED_BYTES: usize = 1 << 20;
const USAGE: &str = "usage: license-keys new-shop <new folder>
       license-keys issue <folder> <text>
       license-keys check <public key> <file>";

fn main() -> ExitCode {
    command::answer(|arguments| run(arguments, counts_of_this_account))
}

/// `KeyFolder` makes the key with it, and reads the key back with it.
fn structure() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Balanced, TREE_DEPTH)
}

/// `counts` says where this account counts its signatures, and makes that place on Windows: only a key that is made or that signs asks for it.
fn run(
    arguments: &[OsString],
    counts: impl Fn() -> Result<PathBuf, String>,
) -> Result<String, Box<dyn Error>> {
    match arguments {
        [verb, folder] if verb == "new-shop" => {
            KeyFolder::create(Path::new(folder), &counts()?, structure()?)?;
            Ok(format!("{}/key.public: put it in your program", folder.display()))
        }
        [verb, folder, text] if verb == "issue" => {
            let text = text.to_str().ok_or("the text of a license must be in UTF-8")?;
            refuse_a_text_that_would_change(text)?;
            let mut key = KeyFolder::open(Path::new(folder), &counts()?, structure()?, PATIENCE)?;
            let (signature, kind) = key.sign(text.as_bytes(), CONTEXT)?;
            if let Kind::Long(why) = kind {
                command::tell(format_args!("a long license: {why}")); // not in the license, which is copied into a mail
            }
            Ok(written(text, &signature))
        }
        [verb, public, pasted] if verb == "check" => {
            let pasted = read_small(Path::new(pasted), MOST_PASTED_BYTES)?;
            Ok(check(&read_public_key(Path::new(public))?, &String::from_utf8_lossy(&pasted))?)
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests;
