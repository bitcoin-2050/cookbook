//! Sends files from one computer to another, to somebody that you know and to nobody else.
//!
//! `send-file new-keys <name>`: once for each of the two, who give each other their public key
//! `send-file receive <address> <secret key> <folder of the keys of friends> <inbox>`
//! `send-file send <address> <secret key> <public key of the friend> <file>`

use std::error::Error;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../p2p/shared/nodes.rs"]
mod nodes;
#[path = "../shared/on_screen.rs"]
mod on_screen;
mod transfer;

use nodes::{end_with, note, print, words_of_the_command};
use transfer::{Received, open_to_send, receive, send};

const PURPOSE: &str = "send-file v3";

const USAGE: &str = "usage: send-file new-keys <name>
       send-file receive <address> <secret key> <folder of the keys of friends> <inbox>
       send-file send <address> <secret key> <public key of the friend> <file>";

fn main() -> ExitCode {
    let words = words_of_the_command();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            print(format_args!("{name}.secret: keep it here"));
            print(format_args!("{name}.public: for your friend, {}", fingerprint(&person.key)));
        }
        ["receive", address, secret, friends, inbox] => {
            let friends = PeopleInFolder::new(Path::new(friends))?;
            let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, friends)?;
            let listener =
                TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
            note(format_args!("waiting for files on {address}"));
            let inbox = PathBuf::from(inbox);
            serve(&listener, &Arc::new(door), move |caller, friend| match friend {
                Ok(mut friend) => {
                    match receive(&mut friend, &inbox) {
                        Ok(Received::Now(path)) => {
                            note(format_args!("{} has arrived", path.display()));
                        }
                        Ok(Received::Before(path)) => {
                            note(format_args!(
                                "{} was there, and they know it now",
                                path.display()
                            ));
                        }
                        Err(error) => note(format_args!("{}: {error}", friend.person().name)),
                    }
                    friend.hang_up().ok(); // the outcome is known, whatever becomes of the call
                }
                Err(refusal) => note(format_args!("{caller}: {refusal}")),
            })?;
        }
        ["send", address, secret, friend, file] => {
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let friend = read_person(Path::new(friend))?;
            let name = friend.name.clone();
            // Seen before the call: nobody is disturbed for a file that is not here, or that they would refuse.
            open_to_send(Path::new(file)).map_err(|error| format!("{file}: {error}"))?;
            let kept = caller
                .call(address, &friend)
                .map_err(Box::from)
                .and_then(|friend| send(friend, Path::new(file)))
                .map_err(|error: Box<dyn Error>| format!("{file}: {error}"))?;
            print(format_args!("{file}: {name} has it, as {kept}"));
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
