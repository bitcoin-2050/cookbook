//! A game where everybody sees everybody move, thirty times a second. Nobody moves in the place of another.
//!
//! `game-server try`: two players, and somebody who holds the cable of one of them
//! `game-server new-key <folder> <player>`: once for each player, whose name it is in the game
//! `game-server serve <address> <folder of the keys>`
//! `game-server play <address> <key>`, then north, south, east or west

extern crate alloc;

use std::error::Error;
use std::io::{BufRead, stdin};
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

#[path = "../shared/again.rs"]
mod again;
#[path = "../shared/command_line.rs"]
mod command_line;
mod demo;
mod game;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/intruder.rs"]
mod intruder;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/link.rs"]
mod link;
mod player;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/session.rs"]
mod session;

use command_line::{print, show, warn};
use game::Direction;
use link::{LinkError, Speaker, listen_on, new_key_for};

const USAGE: &str = "give try, or new-key <folder> <player>, or serve <address> <folder of the keys>, \
                     or play <address> <key>";

fn main() -> ExitCode {
    command_line::run("game-server", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["try"] => demo::play()?.iter().for_each(print),
        ["new-key", folder, player] => print(new_key_for(folder, player)?),
        ["serve", address, keys] => {
            let keys = Path::new(keys);
            game::serve(&game::line(Arc::new(warn)), &listen_on(address, keys)?, keys)
        }
        ["play", address, key] => {
            let line = game::line(Arc::new(warn));
            // The keyboard goes on through the calls, and speaks to the last one.
            let hand: Arc<Mutex<Option<Speaker>>> = Arc::default();
            let typing = Arc::clone(&hand);
            thread::spawn(move || send_what_is_typed(&typing));
            again::for_ever(address, warn, || {
                let start = |speaker| {
                    *hand.lock().unwrap_or_else(PoisonError::into_inner) = Some(speaker);
                };
                player::play(&line, address, Path::new(key), start, |world| show(world))
            })
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn send_what_is_typed(hand: &Mutex<Option<Speaker>>) {
    for line in stdin().lock().split(b'\n').map_while(Result::ok) {
        let word = String::from_utf8_lossy(&line);
        let word = word.trim();
        if Direction::called(word).is_none() {
            warn("type north, south, east or west");
            continue;
        }
        let speaker = hand.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let sent =
            speaker.ok_or(LinkError::Cut).and_then(|speaker| speaker.say(&[word.as_bytes()]));
        if let Err(error) = sent {
            // A step that leaves a minute late would go to another place than the one that they saw.
            warn(format_args!("you did not move: {error}"));
        }
    }
}

#[cfg(test)]
mod tests;
