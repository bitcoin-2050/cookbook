//! Makes a key, signs files and verifies them, with signatures made to resist quantum computers.
//!
//! `sign-files keygen <secret key> <public key>`
//! `sign-files public <secret key> <public key>`: makes the public file again
//! `sign-files sign <secret key> <file> <signature>`
//! `sign-files verify <public key> <file> <signature>`

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/files.rs"]
mod files;
#[cfg(test)]
#[path = "../shared/files_tests.rs"]
mod files_tests;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/keys.rs"]
mod keys;
mod signing;

use keys::{keygen, read_public_key, read_secret_key, structure_of_keys, write_public_key};
use signing::{check, sign};

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let (verb, paths) = arguments.split_first().ok_or(USAGE)?;
    let paths: Vec<&Path> = paths.iter().map(Path::new).collect();
    match (verb.to_str(), paths.as_slice()) {
        (Some("keygen"), &[secret, public]) => keygen(secret, public),
        (Some("public"), &[secret, public]) => {
            write_public_key(public, &read_secret_key(secret, structure_of_keys()?)?)?;
            Ok(format!("{}: give it to those who verify", public.display()))
        }
        (Some("sign"), &[secret, file, signature]) => {
            sign(&read_secret_key(secret, structure_of_keys()?)?, file, signature)?;
            Ok(format!("{}: signed", signature.display()))
        }
        (Some("verify"), &[public, file, signature]) => {
            check(&read_public_key(public)?, file, signature)?;
            Ok(format!("{}: a good signature", file.display()))
        }
        _ => Err(USAGE.into()),
    }
}

const USAGE: &str = "usage: sign-files keygen <secret key> <public key>
       sign-files public <secret key> <public key>
       sign-files sign <secret key> <file> <signature>
       sign-files verify <public key> <file> <signature>";

#[cfg(test)]
mod tests;
