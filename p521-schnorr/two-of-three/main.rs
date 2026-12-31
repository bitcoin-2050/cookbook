//! Several people share a key, and enough of them sign for all: two out of three, three out of five. The signature is checked as any
//! other, with one public key.
//!
//! `two-of-three deal <folder of the people> <how many sign> <new folder>`: a folder for each of them, to give by hand
//! `two-of-three sign <my secret key> <folder of the people> <my share> <text> <signature> <name>...`: with those who are named
//! `two-of-three`: three people on this computer, and strangers who try to sign
//!
//! `sign-messages` makes the keys of the people, and verifies the signature. `make-key-together` makes a key that nobody ever has.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/attacker.rs"]
#[allow(dead_code, reason = "the demonstration takes what it needs")]
mod attacker;
mod board;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/keys.rs"]
mod keys;
#[path = "../shared/known_peer.rs"]
mod known_peer;
#[path = "../shared/meeting.rs"]
mod meeting;
mod order;
#[path = "../shared/paper.rs"]
mod paper;
#[path = "../shared/relay.rs"]
mod relay;
#[path = "../shared/signing.rs"]
mod signing;
#[path = "../shared/town.rs"]
mod town;

use board::deal;
use meeting::{Members, Patience};
use order::Order;

const USAGE: &str = "usage: two-of-three deal <folder of the people> <how many sign> <new folder>
       two-of-three sign <my secret key> <folder of the people> <my share> <text> <signature> <name>...";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [] => demonstration::run(),
        [verb, people, needed, folder] if verb == "deal" => {
            let needed = needed.to_str().and_then(|needed| needed.parse().ok());
            let needed = needed.ok_or("how many of them sign: a number is expected")?;
            let members = Members::read(Path::new(people))?;
            deal(&members, needed, Path::new(folder))?;
            let names = members.names().join(", ");
            Ok(format!("{}: a share for {names}, and {needed} of them sign", folder.display()))
        }
        [verb, secret, people, share, text, signature, with @ ..]
            if verb == "sign" && !with.is_empty() =>
        {
            let with: Option<Vec<&str>> = with.iter().map(|name| name.to_str()).collect();
            let order = Order {
                secret: Path::new(secret),
                people: Path::new(people),
                share: Path::new(share),
                text: text.to_str().ok_or("the text must be in UTF-8")?,
                signature: Path::new(signature),
                with: with.ok_or("a name is not in UTF-8")?,
            };
            order.sign(Patience::USUAL, &|line| command::tell(line))
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests;
