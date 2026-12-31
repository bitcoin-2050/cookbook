//! The card of a dossier: its name, its version, its size, and the SHA-256 of each sealed piece, signed by the headquarters. With it, a
//! piece that a post gives back is known to be the right one before it is opened.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

/// Ties a signature to the cards of this organisation. Write your own.
const CONTEXT: &[u8] = b"card of a dossier of my-organisation v1";
const FIRST_LINE: &str = "card of a dossier v1";
const SIGNED: &str = "signed ";
const MOST_NAME_BYTES: usize = 60;
/// 64 GB in pieces of 256 KB.
const MOST_PIECES: usize = 1 << 18;

pub type Digest = [u8; 32];
pub type Salt = [u8; 16];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    /// One more each time that the dossier is put away again: an old card, good in its day, does not pass for the last one.
    pub version: u32,
    /// Drawn for this card alone. The key of its pieces is made with it, so that no two dossiers are ever sealed in the same way.
    pub salt: Salt,
    pub size_bytes: u64,
    /// The SHA-256 of each piece, as the posts have it: sealed.
    pub pieces: Vec<Digest>,
}

impl Card {
    /// Which pieces of which dossier: what the posts are asked for.
    pub fn label(&self) -> String {
        format!("{} {}", self.name, self.version)
    }

    fn unsigned(&self) -> String {
        let pieces: String = self.pieces.iter().map(|piece| hex::encode(piece) + "\n").collect();
        let Self { name, version, size_bytes, .. } = self;
        format!("{FIRST_LINE}\n{name} {version} {} {size_bytes}\n{pieces}", hex::encode(&self.salt))
    }

    pub fn sign(&self, key: &SecretKey) -> Result<String, String> {
        let text = self.unsigned();
        let signature = sign_stateless(&Sha256::digest(text.as_bytes()), CONTEXT, key, None);
        let signature = signature.map_err(|error| error.to_string())?;
        Ok(format!("{text}{SIGNED}{}\n", hex::encode(signature.as_bytes())))
    }

    /// Believes nothing of a card before its signature is good: it comes from a post, and a post may have been taken.
    pub fn read(signed: &str, public_key: &[u8]) -> Result<Self, String> {
        const DAMAGED: &str = "this card is damaged, or was not signed by this headquarters";
        let end = signed.rfind(SIGNED).ok_or(DAMAGED)?;
        let (text, signature) = signed.split_at(end);
        let signature =
            signature.strip_prefix(SIGNED).and_then(|digits| hex::decode(digits.trim_end()).ok());
        let digest = Sha256::digest(text.as_bytes());
        verify(&digest, &signature.ok_or(DAMAGED)?, CONTEXT, public_key).map_err(|_| DAMAGED)?;
        let mut lines = text.lines();
        let head = lines.next().filter(|line| *line == FIRST_LINE).and_then(|_| lines.next());
        let words: Vec<&str> = head.ok_or(DAMAGED)?.split(' ').collect();
        let [name, version, salt, size] = words[..] else { return Err(DAMAGED.to_owned()) };
        let pieces: Option<Vec<Digest>> =
            lines.map(|line| hex::decode(line).ok()?.try_into().ok()).collect();
        let card = Self {
            name: name.to_owned(),
            version: version.parse().map_err(|_| DAMAGED)?,
            salt: hex::decode(salt).ok().and_then(|salt| salt.try_into().ok()).ok_or(DAMAGED)?,
            size_bytes: size.parse().map_err(|_| DAMAGED)?,
            pieces: pieces.filter(|pieces| pieces.len() <= MOST_PIECES).ok_or(DAMAGED)?,
        };
        Ok(card)
    }
}

/// A name becomes a name of file at the posts: plain letters, and nothing that leads to another folder.
pub fn check_name(name: &str) -> Result<(), String> {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_".contains(letter);
    if name.is_empty() || name.len() > MOST_NAME_BYTES || !name.chars().all(is_plain) {
        return Err(format!("{name:?}: a dossier is named with letters, digits, - and _"));
    }
    Ok(())
}
