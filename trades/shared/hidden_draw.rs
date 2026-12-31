//! A draw that nobody chooses, and that nobody knows before you open it.
//!
//! You take a secret at random, and publish its fingerprint with all that decides the draw and the number of a block of Bitcoin that does not
//! exist yet. The numbers come from the secret and from the block together. You did not choose them: the block came after your secret. And nobody
//! else has them, though everybody has the block: they lack the secret. Give it at the end, and everybody finds the same numbers.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt;
use std::fs;
use std::io::Write;
use std::path::Path;

use bitcoin2050_primitives::{BlockHash, HmacSha256, Sha256, hex};

use crate::new_file::{NewFile, refuse_if_others_read};

const SECRET_BYTES: usize = 32;
/// Ties the numbers to this way of drawing them. Change it when the way changes: a draw of before must not seem to be false.
const PURPOSE: &str = "hidden draw v1";

/// Whoever has it, once the block is there, knows the whole draw.
pub struct Secret([u8; SECRET_BYTES]);

impl Secret {
    /// Takes a secret at random and writes it in a file that nobody else on this computer reads. Never over another one: what was announced with
    /// it could no longer be opened.
    pub fn make(file: &Path) -> Result<Self, String> {
        let mut bytes = [0; SECRET_BYTES];
        getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
        let written = NewFile::create_private(file).and_then(|mut new| {
            writeln!(new, "{}", hex::encode(&bytes))?;
            new.keep()
        });
        written.map_err(|error| error.to_string())?;
        Ok(Self(bytes))
    }

    pub fn read(file: &Path) -> Result<Self, String> {
        let text =
            fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))?;
        let bytes = hex::decode(text.trim()).ok().and_then(|bytes| bytes.try_into().ok());
        let bytes = bytes.ok_or_else(|| format!("{}: this is not a secret", file.display()))?;
        refuse_if_others_read(file, "secret").map_err(|error| error.to_string())?;
        Ok(Self(bytes))
    }

    /// Says which secret it is, and nothing of it.
    fn fingerprint(&self) -> String {
        hex::encode(&Sha256::digest(&self.0))
    }
}

/// All that decides the draw, but for the block. Publish it before this block comes.
#[derive(Debug, PartialEq, Eq)]
pub struct Announcement {
    block: usize,
    network: String,
    plan: String,
    secret: String,
}

impl Announcement {
    /// `plan` is the whole text of what you will do with the numbers: whoever could change it later would choose the draw.
    pub fn new(network: &str, block: usize, plan: &str, secret: &Secret) -> Self {
        let plan = hex::encode(&Sha256::digest(plan.as_bytes()));
        Self { block, network: network.to_owned(), plan, secret: secret.fingerprint() }
    }

    /// The SHA-256 of its words.
    pub fn fingerprint(&self) -> String {
        hex::encode(&Sha256::digest(self.to_string().as_bytes()))
    }

    /// `announced` is the fingerprint that everybody saw.
    pub fn check(&self, announced: &str) -> Result<(), String> {
        if self.fingerprint().eq_ignore_ascii_case(announced) {
            return Ok(());
        }
        let now = self.fingerprint();
        Err(format!(
            "this is not what was announced. Now it is `{self}`, whose fingerprint is {now}"
        ))
    }
}

impl fmt::Display for Announcement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { block, network, plan, secret } = self;
        write!(formatter, "block {block} of {network}, plan {plan}, secret {secret}")
    }
}

/// The numbers of the draw, for whoever has the secret.
pub struct HiddenDraw {
    key: [u8; SECRET_BYTES],
}

impl HiddenDraw {
    /// Opens the draw, for whoever has the secret of the announcement and has seen the hash of its block.
    pub fn open(announcement: &Announcement, secret: &Secret, block: &BlockHash) -> Self {
        let said = format!("{PURPOSE}\n{block}\n{}", announcement.fingerprint());
        Self { key: HmacSha256::digest(&secret.0, said.as_bytes()) }
    }

    /// Numbers for one use, in the same order each time. Those of another use say nothing of them.
    pub fn numbers(&self, purpose: &str) -> Numbers {
        let mut keyed = HmacSha256::new(&self.key);
        keyed.update(format!("numbers\n{purpose}\n").as_bytes());
        Numbers { keyed, turn: 0, left: Vec::new() }
    }

    /// A seal that only the secret makes. Whoever holds one can check it when the secret is given, and learns nothing from it before.
    pub fn seal(&self, text: &str) -> String {
        hex::encode(&HmacSha256::digest(&self.key, format!("seal\n{text}").as_bytes()))
    }
}

pub struct Numbers {
    keyed: HmacSha256,
    turn: u64,
    left: Vec<u32>,
}

impl Numbers {
    /// A number from 0 to `limit`, without it. Each comes as often as the others.
    pub fn below(&mut self, limit: u32) -> u32 {
        // The first multiples of `limit` are as many for each remainder. What is above them would favour the small ones: it is drawn again.
        let limit = limit.max(1);
        let fair = u32::MAX - u32::MAX % limit;
        loop {
            let number = self.next_number();
            if number < fair {
                return number % limit;
            }
        }
    }

    /// Puts things in an order where each one comes as often as any other (Fisher and Yates).
    pub fn shuffle<Thing>(&mut self, things: &mut [Thing]) {
        for last in (1..things.len()).rev() {
            let limit = u32::try_from(last + 1).unwrap_or(u32::MAX);
            things.swap(last, self.below(limit) as usize);
        }
    }

    fn next_number(&mut self) -> u32 {
        loop {
            if let Some(number) = self.left.pop() {
                return number;
            }
            let mut hmac = self.keyed.clone();
            hmac.update(&self.turn.to_be_bytes());
            self.turn += 1;
            let digest = hmac.finalize();
            let (numbers, _) = digest.as_chunks::<4>();
            self.left = numbers.iter().rev().map(|bytes| u32::from_be_bytes(*bytes)).collect();
        }
    }
}
