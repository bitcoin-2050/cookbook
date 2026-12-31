//! Codes that work once and end by themselves: an invitation, a link to choose a new password, the session of a visitor.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};
use std::path::Path;

use bitcoin2050_primitives::hex;

use crate::things::{Key, NotDone, NotOpened, Thing, Things, key_of};

/// 256 bits: nobody finds a code by trying, and nobody types one, since it is in a link.
const CODE_BYTES: usize = 32;
/// How many are thrown away in one step: the others are served between two steps.
const MOST_IN_ONE_STEP: usize = 10_000;
/// What the folder keeps, as it is written there.
pub const KEPT: &str = "invitations";

/// The codes that still work. The folder has the SHA-256 of each and not the code: who copies it can enter nowhere.
pub struct Invitations {
    pub things: Things,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    NotACode,
    UsedOrUnknown,
    Ended { seconds_ago: u64 },
    NoName,
    TooLarge,
    NoRandomNumbers,
    Failed(String),
}

impl Invitations {
    /// The first invitation makes the folder.
    pub fn open_or_make(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: Things::open_or_make(folder, KEPT)? })
    }

    pub fn open(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: Things::open(folder, KEPT)? })
    }

    /// Gives the code to put in the link. `ends_at` is a time in seconds since 1970.
    pub fn invite(&mut self, guest: &str, ends_at: u64) -> Result<String, Refusal> {
        if guest.trim().is_empty() {
            return Err(Refusal::NoName);
        }
        let mut random = [0; CODE_BYTES];
        getrandom::fill(&mut random).map_err(|_| Refusal::NoRandomNumbers)?;
        let code = hex::encode(&random);
        let invitation = Thing { number: ends_at, text: guest.as_bytes().to_vec() };
        self.things.change(&[], vec![(key_of(code.as_bytes()), invitation)])?;
        Ok(code)
    }

    /// Who this code is for. It works as often as you ask: this is what a session needs.
    pub fn look(&self, code: &str, now: u64) -> Result<String, Refusal> {
        let invitation = self.things.get(&key_of_code(code)?)?.ok_or(Refusal::UsedOrUnknown)?;
        let ends_at = invitation.number;
        if ends_at <= now {
            return Err(Refusal::Ended { seconds_ago: now - ends_at });
        }
        Ok(String::from_utf8_lossy(&invitation.text).into_owned())
    }

    /// The same, once: the code no longer works after it. It is also how somebody signs out.
    pub fn accept(&mut self, code: &str, now: u64) -> Result<String, Refusal> {
        let guest = self.look(code, now)?;
        self.things.change(&[key_of_code(code)?], Vec::new())?;
        Ok(guest)
    }

    /// Throws away those that ended, and gives their number. They work no more in any case: this is for the room that they take.
    pub fn throw_ended_away(&mut self, now: u64) -> Result<usize, Refusal> {
        let mut ended: Vec<Key> = Vec::new();
        self.things.now()?.each(|key, invitation| {
            if invitation.number <= now {
                ended.push(*key);
            }
        })?;
        for keys in ended.chunks(MOST_IN_ONE_STEP) {
            self.things.change(keys, Vec::new())?;
        }
        Ok(ended.len())
    }
}

/// A code copied out of a message often brings a space or the end of a line with it, and some programs write it in capitals.
fn key_of_code(code: &str) -> Result<Key, Refusal> {
    let letters = code.chars().filter(|letter| !letter.is_whitespace());
    let letters: String = letters.map(|letter| letter.to_ascii_lowercase()).collect();
    let is_code = hex::decode(&letters).is_ok_and(|bytes| bytes.len() == CODE_BYTES);
    if is_code { Ok(key_of(letters.as_bytes())) } else { Err(Refusal::NotACode) }
}

impl From<NotDone> for Refusal {
    fn from(error: NotDone) -> Self {
        match error {
            NotDone::NotThere(_) => Self::UsedOrUnknown,
            NotDone::TooLarge(_) => Self::TooLarge,
            other => Self::Failed(other.to_string()),
        }
    }
}

impl Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotACode => write!(
                formatter,
                "a code has {} letters and digits, from 0 to 9 and from a to f: copy it again, whole",
                2 * CODE_BYTES
            ),
            // `throw_ended_away` leaves nothing of those that ended.
            Self::UsedOrUnknown => {
                formatter.write_str("this code was used already, ended long ago, or was never made")
            }
            Self::Ended { seconds_ago } => {
                write!(formatter, "this code ended {} ago", in_words(*seconds_ago))
            }
            Self::NoName => formatter.write_str("say who this code is for"),
            Self::TooLarge => formatter.write_str("this name is too long, or its end too far away"),
            Self::NoRandomNumbers => formatter.write_str("the system gives no random numbers"),
            Self::Failed(reason) => write!(formatter, "nothing is sure, try again: {reason}"),
        }
    }
}

/// For the guest who reads it: "7 days", and not "604800 seconds".
fn in_words(seconds: u64) -> String {
    const LONGER: [(u64, &str); 3] = [(24 * 60 * 60, "day"), (60 * 60, "hour"), (60, "minute")];
    let longest = LONGER.into_iter().find(|(in_seconds, _)| seconds >= *in_seconds);
    let (in_seconds, unit) = longest.unwrap_or((1, "second"));
    let count = seconds / in_seconds;
    let ending = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{ending}")
}

impl std::error::Error for Refusal {}
