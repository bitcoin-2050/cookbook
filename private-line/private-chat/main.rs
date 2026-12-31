//! A conversation between two people, from one terminal to the other: nobody else reads it, and each knows who the other is.
//!
//! `private-chat new-keys <your name>`: once for each, who give each other their public key
//! `private-chat wait <address> <your secret key> <folder of the keys of friends>`
//! `private-chat call <address> <your secret key> <public key of the friend>`, then type

use std::error::Error;
use std::io::{BufRead, stdin};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person,
};

mod chat;
#[path = "../../p2p/shared/nodes.rs"]
mod nodes;
#[path = "../shared/on_screen.rs"]
mod on_screen;

use chat::{LONGEST_SILENCE, talk, wait_for_a_friend};
use nodes::{end_with, note, print, show, words_of_the_command};
use on_screen::on_screen;

const PURPOSE: &str = "private-chat v2";

const USAGE: &str = "usage: private-chat new-keys <your name>
       private-chat wait <address> <your secret key> <folder of the keys of friends>
       private-chat call <address> <your secret key> <public key of the friend>";

fn main() -> ExitCode {
    let words = words_of_the_command();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    let friend = match words {
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            print(format_args!("{name}.secret: keep it here"));
            print(format_args!("{name}.public: for your friend, {}", fingerprint(&person.key)));
            return Ok(());
        }
        ["wait", address, secret, friends] => {
            let friends = PeopleInFolder::new(Path::new(friends))?;
            let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, friends)?;
            let listener =
                TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
            print(format_args!("waiting for a friend on {address}"));
            let refused = |caller, refusal| note(format_args!("{caller}: {refusal}"));
            wait_for_a_friend(listener, Arc::new(door), refused)
                .ok_or("nobody can call any more")?
        }
        ["call", address, secret, friend] => {
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let friend = read_person(Path::new(friend))?;
            caller.call(address, &friend)?
        }
        _ => return Err(USAGE.into()),
    };
    Ok(talk(friend, &typed_lines(), LONGEST_SILENCE, show)?)
}

/// What is typed, a line at a time.
fn typed_lines() -> Receiver<String> {
    let (sender, typed) = channel();
    thread::spawn(move || {
        for line in stdin().lock().split(b'\n').map_while(Result::ok) {
            if sender.send(on_screen(line.trim_ascii_end())).is_err() {
                return;
            }
        }
    });
    typed
}

#[cfg(test)]
mod tests;
