//! Several people sign one text together, each at their own computer. The signature is checked as any other, with the joint key, and
//! nobody can tell from it that several people signed. Nobody sees the secret key of another.
//!
//! `sign-together <my secret key> <folder of the people> <text> <result>`: each of them runs this, with the same folder and text
//! `sign-together`: Ana and Ben on this computer, and strangers who try to take part
//!
//! Each gets `<result>.public`, the joint key, and `<result>.signature`. `sign-messages` makes the keys, and verifies the result.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/attacker.rs"]
#[allow(dead_code, reason = "the demonstration takes what it needs")]
mod attacker;
#[path = "../shared/command.rs"]
mod command;
mod contract;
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
#[path = "../shared/paper.rs"]
mod paper;
#[path = "../shared/relay.rs"]
mod relay;
#[path = "../shared/signing.rs"]
mod signing;
#[path = "../shared/town.rs"]
mod town;

use contract::sign;
use meeting::Patience;

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [] => demonstration::run(),
        [secret, people, text, result] => {
            let text = text.to_str().ok_or("the text must be in UTF-8")?;
            let told = |line: &str| command::tell(line);
            sign(
                Path::new(secret),
                Path::new(people),
                text,
                Path::new(result),
                Patience::USUAL,
                &told,
            )
        }
        _ => {
            Err("usage: sign-together <my secret key> <folder of the people> <text> <result>"
                .into())
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "../shared/known_peer_tests.rs"]
mod known_peer_tests;
