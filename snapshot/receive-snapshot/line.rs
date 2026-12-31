//! The file goes from one computer to the other in pieces, on a line that nobody else reads or changes. The one who receives asks for
//! each piece, and stops as soon as something is wrong. One false amount is seen at the end alone, with the hash of all the coins.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use bitcoin2050_private_line::{CallError, Caller, KnownPeer, MOST_BYTES, Person};

use crate::receive::{Kept, receive};
use crate::trusted::NodeAnswer;

/// Both ends give this name: these keys are worth nothing in another program.
pub const PURPOSE: &str = "receive-snapshot v1";
/// A slow disk at the other end may need time for a piece, or to keep the whole.
const PATIENCE: Duration = Duration::from_secs(60);

/// Sends the file, and comes back once the other end has checked it and kept it.
pub fn send(
    address: &str,
    caller: &Caller,
    receiver: &Person,
    mut file: impl Read,
) -> Result<String, Box<dyn Error>> {
    let mut line = caller.call(address, receiver)?;
    line.say("snapshot", b"")?;
    let mut piece = Vec::new();
    loop {
        // The other end says no here, in the middle of the file or at its end.
        match line.hear_within(PATIENCE)?.ok_or(CallError::Silence)? {
            (word, _) if word == "more" => {
                piece.clear();
                file.by_ref().take(MOST_BYTES as u64).read_to_end(&mut piece)?;
                line.say("piece", &piece)?; // an empty one is the end of the file
            }
            (word, text) if word == "kept" => {
                line.hang_up().ok(); // it is kept, whatever becomes of the call
                return Ok(String::from_utf8_lossy(&text).into_owned());
            }
            (heard, _) => {
                return Err(CallError::AnotherWord { heard, expected: "more".to_owned() }.into());
            }
        }
    }
}

/// Takes one file from somebody who was let in.
pub fn take(
    mut line: KnownPeer,
    answer: Option<&NodeAnswer>,
    folder: &Path,
) -> Result<Kept, Box<dyn Error>> {
    line.hear("snapshot")?;
    let mut pieces = Pieces { line, piece: Vec::new(), given: 0, is_over: false };
    match receive(&mut pieces, answer, folder) {
        Ok(kept) => {
            let coins = if kept.coin_count == 1 { "coin" } else { "coins" };
            let text = format!("{} {coins}, all true", kept.coin_count);
            pieces.line.say("kept", text.as_bytes())?;
            pieces.line.hang_up().ok(); // the file is here, whatever becomes of the call
            Ok(kept)
        }
        Err(refusal) => {
            pieces.line.decline(&refusal.to_string()).ok(); // the line may be what has failed
            Err(refusal)
        }
    }
}

/// The pieces that come, as one file that is read from its start to its end.
struct Pieces {
    line: KnownPeer,
    piece: Vec<u8>,
    given: usize,
    is_over: bool,
}

impl Read for Pieces {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.given == self.piece.len() && !self.is_over {
            self.line.say("more", b"").map_err(io::Error::other)?;
            self.piece = self.line.hear("piece").map_err(io::Error::other)?;
            self.given = 0;
            self.is_over = self.piece.is_empty();
        }
        let count = self.piece.get(self.given..).unwrap_or_default().read(buffer)?;
        self.given += count;
        Ok(count)
    }
}
