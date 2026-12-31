//! A journal that nobody rewrites in secret: each line holds the digest of all those before it, and a signature now and then
//! covers the whole.
//!
//! `signed-journal keygen <secret key> <public key>`: the same keys as those of `sign-files keygen`
//! `signed-journal add <journal> <text>`: adds a line. It takes no key
//! `signed-journal sign <secret key> <journal> first`: covers every line so far, the first time
//! `signed-journal sign <secret key> <journal> <digest>`: the next times, once a day for instance. The digest is the one that the last gave
//! `signed-journal check <public key> <journal>`: the lines, and how many of them are signed: one at least
//! `signed-journal check <public key> <journal> <digest>`: the digest is one that `sign` gave, and that you kept elsewhere
//! `signed-journal check <public key> <journal> unsigned`: takes a journal that is not signed yet too

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use bitcoin2050_primitives::hex;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod journal;
#[path = "../shared/keys.rs"]
mod keys;
use counted::counted;

use files::named;
use journal::{Before, Journal, Proof, check};
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};

/// How long to wait for another program that writes in the same journal.
const PATIENCE: Duration = Duration::from_secs(10);
const USAGE: &str = "usage: signed-journal keygen <secret key> <public key>
       signed-journal add <journal> <text>
       signed-journal sign <secret key> <journal> <first, or the last digest>
       signed-journal check <public key> <journal> [digest, or unsigned]";

const WHAT_THE_SIGNER_KNOWS: &str = "somebody may have written this journal again since the last signature. Say `first` when nobody signed \
                                     it yet, or else the digest that the last signature gave";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [verb, secret, public] if verb == "keygen" => keygen(Path::new(secret), Path::new(public)),
        [verb, path, text] if verb == "add" => {
            let text = text.to_str().ok_or("the text of a line must be in UTF-8")?;
            let line = Journal::open(Path::new(path), PATIENCE)?.add(text)?;
            Ok(format!("{}: line {line}", path.display()))
        }
        [verb, _, _] if verb == "sign" => Err(WHAT_THE_SIGNER_KNOWS.into()),
        [verb, secret, path, before] if verb == "sign" => {
            let before = read_before(before)?;
            let secret_key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            fs::metadata(path).map_err(|error| named(Path::new(path), &error))?;
            let covered = Journal::open(Path::new(path), PATIENCE)?.sign(&secret_key, before)?;
            let digest = hex::encode(&covered.digest);
            Ok(format!(
                "{}: {} signed, up to {digest}",
                path.display(),
                counted(covered.lines, "line")
            ))
        }
        [verb, public, path, proof @ ..] if verb == "check" && proof.len() < 2 => {
            let proof = proof.first().map_or(Ok(Proof::Signature), read_proof)?;
            let head = check(Path::new(path), &read_public_key(Path::new(public))?, proof)?;
            let (path, lines, signed) = (path.display(), head.lines, head.signed_lines);
            let signed = match signed {
                1 => "one is".to_owned(),
                count => format!("{count} are"),
            };
            Ok(format!("{path}: {}, the first {signed} signed", counted(lines, "line")))
        }
        _ => Err(USAGE.into()),
    }
}

fn read_proof(word: &OsString) -> Result<Proof, &'static str> {
    if word == "unsigned" { Ok(Proof::Nothing) } else { read_digest(word).map(Proof::Digest) }
}

fn read_before(word: &OsString) -> Result<Before, &'static str> {
    if word == "first" { Ok(Before::First) } else { read_digest(word).map(Before::Signed) }
}

fn read_digest(word: &OsString) -> Result<[u8; 32], &'static str> {
    let digest = word.to_str().and_then(|digits| hex::decode(digits).ok());
    digest.and_then(|digest| digest.try_into().ok()).ok_or("a digest has 64 hexadecimal digits")
}

#[cfg(test)]
mod tests;
