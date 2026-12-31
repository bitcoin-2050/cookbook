//! Several people make a key together. Enough of them sign with it, and nobody ever has it whole, not even for a moment.
//!
//! `make-key-together <my secret key> <folder of the people> <how many sign> <my new folder>`: each of them runs this at the same time
//! `make-key-together`: three people on this computer, and strangers who try to take part
//!
//! Each gets a folder with `share` to keep, `group`, and `key.public` for everybody: `two-of-three sign` reads it.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/attacker.rs"]
#[allow(dead_code, reason = "the demonstration takes what it needs")]
mod attacker;
#[path = "../two-of-three/board.rs"]
mod board;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod creation;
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
#[path = "../shared/paper.rs"]
mod paper;
#[path = "../shared/relay.rs"]
mod relay;
#[path = "../shared/signing.rs"]
mod signing;
#[path = "../shared/town.rs"]
mod town;

use creation::make;
use meeting::Patience;

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [] => demonstration::run(),
        [secret, people, needed, folder] => {
            let needed = needed.to_str().and_then(|needed| needed.parse().ok());
            let needed = needed.ok_or("how many of you sign: a number is expected")?;
            let told = |line: &str| command::tell(line);
            make(Path::new(secret), Path::new(people), needed, Path::new(folder), Patience::USUAL, &told)
        }
        _ => Err("usage: make-key-together <my secret key> <folder of the people> <how many sign> <my new folder>"
            .into()),
    }
}

#[cfg(test)]
mod tests;
