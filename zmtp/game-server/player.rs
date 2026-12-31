//! On the side of a player.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::path::Path;

use crate::link::{Line, LinkError, Speaker};

/// Joins the game, gives to `start` what sends the moves, and to `see` the world each time that somebody moved, until the game is over.
pub fn play(
    line: &Line,
    address: &str,
    key_file: &Path,
    start: impl FnOnce(Speaker),
    mut see: impl FnMut(&str),
) -> Result<(), Box<dyn Error>> {
    let mut game = line.call(address, key_file)?;
    start(game.speaker());
    let mut last_world = Vec::new();
    while let Some(message) = game.hear()? {
        let [world] = message.as_slice() else {
            return Err(LinkError::NotTheOtherEnd.into());
        };
        if *world != last_world {
            see(str::from_utf8(world)?);
            last_world.clone_from(world);
        }
    }
    Err("the game is over".into())
}
