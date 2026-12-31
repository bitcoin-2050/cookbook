//! Gives tokens that say who is connected, and checks them with a public key alone.
//!
//! `api-tokens new-key <folder>`: draws the key 1, then 2 the next time, and so on. The last one signs
//! `api-tokens issue <folder> <user> <minutes>`: prints a token
//! `api-tokens check <folder> <token>`: prints the user. It reads the public keys only
//! `api-tokens sign-out <folder> <user>`: takes back all the tokens that this user has now
//! `api-tokens start-over <folder>`: ends every token of everybody, when the list of those who were signed out is lost, or a key stolen

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/keys.rs"]
mod keys;
#[path = "../shared/list.rs"]
mod list;
mod tokens;

use tokens::{Checker, Issuer, SIGNED_OUT, new_key, seconds_since_1970, sign_out, start_over};

const SECONDS_PER_MINUTE: u64 = 60;
const USAGE: &str = "usage: api-tokens new-key <folder>
       api-tokens issue <folder> <user> <minutes>
       api-tokens check <folder> <token>
       api-tokens sign-out <folder> <user>
       api-tokens start-over <folder>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [verb, folder] if verb == "new-key" => {
            let number = new_key(Path::new(folder))?;
            Ok(format!("the key {number} signs from now on"))
        }
        [verb, folder, user, minutes] if verb == "issue" => {
            let minutes: Option<u32> = minutes.to_str().and_then(|minutes| minutes.parse().ok());
            let minutes = minutes.filter(|minutes| *minutes > 0);
            let minutes = minutes
                .ok_or_else(|| format!("the minutes are a whole number, from 1 to {}", u32::MAX))?;
            let end = seconds_since_1970()? + u64::from(minutes) * SECONDS_PER_MINUTE;
            Issuer::open(Path::new(folder))?.issue(text(user)?, end)
        }
        [verb, folder, token] if verb == "check" => {
            let checker = Checker::open(Path::new(folder))?;
            Ok(checker.check(text(token)?, seconds_since_1970()?)?)
        }
        [verb, folder, user] if verb == "sign-out" => {
            let times = sign_out(Path::new(folder), text(user)?)?;
            let (user, folder) = (user.display(), folder.display());
            let is_it_them = if times == 1 {
                " This name is new in the list, and capitals count: is it written as in the token?"
            } else {
                ""
            };
            Ok(format!(
                "{user}: signed out.{is_it_them} Copy {folder}/{SIGNED_OUT} to your services"
            ))
        }
        [verb, folder] if verb == "start-over" => {
            let number = start_over(Path::new(folder))?;
            let folder = folder.display();
            Ok(format!(
                "every token is over, and the key {number} signs from now on. Copy {folder}/{number}.public and {folder}/{SIGNED_OUT} to \
                 your services"
            ))
        }
        _ => Err(USAGE.into()),
    }
}

fn text(argument: &OsStr) -> Result<&str, &'static str> {
    argument.to_str().ok_or("a user and a token are made of plain letters and digits")
}

#[cfg(test)]
mod tests;
