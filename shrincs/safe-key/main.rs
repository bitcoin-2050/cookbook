//! Keeps the main key in a safe, and signs with another one, that can be changed the day it is lost or stolen.
//!
//! `safe-key certify <main secret key> <number> <working public key> <certificate>`: beside the safe
//! `safe-key accept <main public key> <certificate> <folder>`: in your product, which then trusts this key and no other
//! `safe-key verify <main public key> <folder> <file> <signature>`: in your product
//!
//! `sign-files` makes the keys, and signs the files with the working one.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/kept.rs"]
mod kept;
#[path = "../shared/keys.rs"]
mod keys;
#[path = "../sign-files/signing.rs"]
mod signing;
mod trust;

use keys::{read_public_key, read_secret_key, structure_of_keys};
use trust::{Product, certify};

const USAGE: &str =
    "usage: safe-key certify <main secret key> <number> <working public key> <certificate>
       safe-key accept <main public key> <certificate> <folder>
       safe-key verify <main public key> <folder> <file> <signature>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [verb, main_secret, number, public, certificate] if verb == "certify" => {
            let number = number.to_str().and_then(|number| number.parse().ok());
            let number = number.ok_or("the number of a key is a whole number: 1, 2, 3")?;
            let main_key = read_secret_key(Path::new(main_secret), structure_of_keys()?)?;
            let working_key = read_public_key(Path::new(public))?;
            certify(&main_key, number, &working_key, Path::new(certificate))?;
            Ok(format!("{}: key {number}, trusted by the main key", certificate.display()))
        }
        [verb, main_public, certificate, folder] if verb == "accept" => {
            let main_public_key = read_public_key(Path::new(main_public))?;
            let product = Product { main_public_key: &main_public_key, folder: Path::new(folder) };
            let trusted = product.accept(Path::new(certificate))?;
            Ok(format!("{}: key {} is trusted from now on", folder.display(), trusted.number))
        }
        [verb, main_public, folder, file, signature] if verb == "verify" => {
            let main_public_key = read_public_key(Path::new(main_public))?;
            let product = Product { main_public_key: &main_public_key, folder: Path::new(folder) };
            let trusted =
                product.trusted()?.ok_or("no key is trusted yet: accept a certificate")?;
            signing::check(&trusted.public_key, Path::new(file), Path::new(signature))?;
            Ok(format!("{}: a good signature of key {}", file.display(), trusted.number))
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests;
