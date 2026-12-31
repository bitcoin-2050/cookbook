//! Makes a key, signs texts and files, and verifies them, with Schnorr signatures on the curve P-521.
//!
//! `sign-messages keygen <secret key> <public key>`
//! `sign-messages sign <secret key> <text> <signature>`, `sign-messages verify <public key> <text> <signature>`
//! `sign-messages sign-file <secret key> <file> <signature>`, `sign-messages verify-file <public key> <file> <signature>`

use std::error::Error;
use std::ffi::{OsStr, OsString};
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
#[path = "../shared/signing.rs"]
mod signing;

use keys::{make_keys, read_public_key, read_secret_key};
use signing::{
    as_it_is, check, check_text, file_to_sign, refuse_an_unclear_text, sign, text_to_sign,
    write_signature,
};

const USAGE: &str = "usage: sign-messages keygen <secret key> <public key>
       sign-messages sign <secret key> <text> <signature>
       sign-messages verify <public key> <text> <signature>
       sign-messages sign-file <secret key> <file> <signature>
       sign-messages verify-file <public key> <file> <signature>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [verb, secret, public] if verb == "keygen" => {
            let was_there = Path::new(secret).exists();
            make_keys(Path::new(secret), Path::new(public))?;
            let (secret, public) = (secret.display(), public.display());
            let start = if was_there { "it was there and stays the same, " } else { "" };
            Ok(format!(
                "{secret}: {start}keep it for yourself\n{public}: give it to those who verify"
            ))
        }
        [verb, key, signed, signature] => {
            let (key, signature) = (Path::new(key), Path::new(signature));
            let bytes = match verb.to_str() {
                Some("sign" | "verify") => text_to_sign(text(signed)?),
                Some("sign-file" | "verify-file") => file_to_sign(Path::new(signed))?,
                _ => return Err(USAGE.into()),
            };
            if verb == "sign" {
                refuse_an_unclear_text(text(signed)?)?;
            }
            if verb == "sign" || verb == "sign-file" {
                write_signature(signature, &sign(&read_secret_key(key)?, &bytes)?)?;
                return Ok(format!("{}: signed", signature.display()));
            }
            let key = read_public_key(key)?;
            if verb == "verify" {
                let text = text(signed)?;
                check_text(&key, text, signature)?;
                let shown = as_it_is(text);
                if shown != text {
                    return Ok(format!(
                        "a good signature, of a text that is not what it shows: {shown}"
                    ));
                }
            } else {
                check(&key, &bytes, signature)?;
            }
            Ok("a good signature".to_owned())
        }
        _ => Err(USAGE.into()),
    }
}

fn text(argument: &OsStr) -> Result<&str, &'static str> {
    argument.to_str().ok_or("the text must be in UTF-8")
}

#[cfg(test)]
mod tests;
