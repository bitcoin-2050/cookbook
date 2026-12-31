//! An order for a device that nobody will ever touch again: who it is for, its number, until when it is good, what to do, and the
//! signatures of two operators out of three. It crosses the air sealed: whoever listens hears noise.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::path::Path;

use bitcoin2050_primitives::hex;
use bitcoin2050_shrincs::verify;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};

use crate::clock::written;
use crate::key_folder::{KeyFolder, Kind};

/// Ties a signature to the orders of this mission: nothing else that these keys sign is taken for one. Write your own.
const CONTEXT: &[u8] = b"order to a device of my-mission v1";
const FIRST_LINE: &str = "order v1";
const MOST_TEXT_BYTES: usize = 1_000;
const PUBLIC_KEY_BYTES: usize = 48;
/// The number of the operator, and the length of the signature that follows.
const HEAD_OF_A_SIGNATURE: usize = 3;
const NONCE_BYTES: usize = 24;
pub const RADIO_KEY_BYTES: usize = 32;
/// How many of the three operators must sign.
pub const NEEDED: usize = 2;

/// The public keys on board. The place of a key is the number of the operator.
pub type Team = [[u8; PUBLIC_KEY_BYTES]; 3];

/// The new key of an operator: the one word that the device does by itself.
const NEW_KEY: &str = "new key ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub device: String,
    /// One more for each order. The device never goes back.
    pub number: u64,
    /// By the clock on board. From then on, it is refused.
    pub until_seconds: u64,
    pub text: String,
}

impl Order {
    /// What the operators read, and sign to the letter.
    pub fn signed_text(&self) -> String {
        let Self { device, number, until_seconds, text } = self;
        format!(
            "{FIRST_LINE}\nfor: {device}\nnumber: {number}\ngood until: {}\ndo: {text}\n",
            written(*until_seconds)
        )
    }

    fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut value = |field: &str| lines.next()?.strip_prefix(field);
        value(FIRST_LINE).filter(|rest| rest.is_empty())?;
        let order = Self {
            device: value("for: ")?.to_owned(),
            number: value("number: ")?.parse().ok()?,
            until_seconds: crate::clock::seconds_of(value("good until: ")?).ok()?,
            text: value("do: ")?.to_owned(),
        };
        // An order has one way to be written.
        (order.signed_text() == text).then_some(order)
    }

    pub fn check(&self) -> Result<(), String> {
        for line in [&self.device, &self.text] {
            if line.is_empty() || line.len() > MOST_TEXT_BYTES || line.contains(char::is_control) {
                return Err(format!(
                    "{line:?}: one line of 1 to {MOST_TEXT_BYTES} bytes is expected"
                ));
            }
        }
        Ok(())
    }

    /// `new key 1 <96 digits>`: from this order on, operator 1 signs with another key.
    pub fn new_key(operator: usize, key: &[u8]) -> String {
        format!("{NEW_KEY}{operator} {}", hex::encode(key))
    }

    /// The operator and the key, when the order is one of those.
    pub fn as_new_key(&self) -> Option<(usize, [u8; PUBLIC_KEY_BYTES])> {
        let (operator, digits) = self.text.strip_prefix(NEW_KEY)?.split_once(' ')?;
        let operator = operator.parse().ok().filter(|operator| *operator < 3)?;
        Some((operator, hex::decode(digits).ok()?.try_into().ok()?))
    }
}

/// An order and the signatures that it has so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    pub order: Order,
    signatures: Vec<(u8, Vec<u8>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    BadSignature { operator: u8 },
    TooFewOperators { signed: usize },
}

impl Signed {
    pub fn new(order: Order) -> Result<Self, String> {
        order.check()?;
        Ok(Self { order, signatures: Vec::new() })
    }

    /// An operator has read the order, on their own computer, and signs it. Says whether the signature is a short one.
    pub fn sign(
        &mut self,
        team: &Team,
        key: &mut KeyFolder,
        public: &[u8],
    ) -> Result<(u8, Kind), String> {
        let operator =
            team.iter().position(|one| one == public).ok_or("this key is not in the team")?;
        let operator = u8::try_from(operator).map_err(|error| error.to_string())?;
        if self.signatures.iter().any(|(signer, _)| *signer == operator) {
            return Err(format!(
                "operator {operator} has signed it already: another one is needed"
            ));
        }
        let signed = key.sign(self.order.signed_text().as_bytes(), CONTEXT);
        let (signature, kind) = signed.map_err(|error| error.to_string())?;
        self.signatures.push((operator, signature));
        Ok((operator, kind))
    }

    /// What the device asks before it believes a word of an order.
    pub fn check(&self, team: &Team) -> Result<(), Refusal> {
        let mut has_signed = [false; 3];
        let text = self.order.signed_text();
        for (operator, signature) in &self.signatures {
            let bad = Refusal::BadSignature { operator: *operator };
            let key = team.get(usize::from(*operator)).ok_or(bad)?;
            verify(text.as_bytes(), signature, CONTEXT, key).map_err(|_| bad)?;
            // The same operator twice counts once.
            has_signed[usize::from(*operator)] = true;
        }
        let signed = has_signed.iter().filter(|has_signed| **has_signed).count();
        if signed < NEEDED { Err(Refusal::TooFewOperators { signed }) } else { Ok(()) }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let text = self.order.signed_text();
        let mut bytes = u16::try_from(text.len()).unwrap_or(u16::MAX).to_be_bytes().to_vec();
        bytes.extend(text.as_bytes());
        for (operator, signature) in &self.signatures {
            bytes.push(*operator);
            bytes.extend(u16::try_from(signature.len()).unwrap_or(u16::MAX).to_be_bytes());
            bytes.extend(signature);
        }
        bytes
    }

    /// From a file, or from the radio: any bytes at all.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (length, rest) = bytes.split_first_chunk()?;
        let (text, mut rest) = rest.split_at_checked(usize::from(u16::from_be_bytes(*length)))?;
        let order = Order::read(str::from_utf8(text).ok()?)?;
        let mut signatures = Vec::new();
        while !rest.is_empty() && signatures.len() < 3 {
            let ([operator, high, low], after) = rest.split_first_chunk::<HEAD_OF_A_SIGNATURE>()?;
            let length = usize::from(u16::from_be_bytes([*high, *low]));
            let (signature, after) = after.split_at_checked(length)?;
            signatures.push((*operator, signature.to_vec()));
            rest = after;
        }
        rest.is_empty().then_some(Self { order, signatures })
    }
}

/// Closes a message for the air. The radio key is shared by the ground and by one device: it hides, and the signatures prove.
pub fn seal(message: &[u8], radio_key: &[u8; RADIO_KEY_BYTES]) -> Result<Vec<u8>, String> {
    let mut nonce = [0; NONCE_BYTES];
    getrandom::fill(&mut nonce).map_err(|error| error.to_string())?;
    let sealed = cipher(radio_key).encrypt(&XNonce::from(nonce), message);
    let sealed = sealed.map_err(|_| "this message cannot be sealed".to_owned())?;
    Ok([nonce.as_slice(), &sealed].concat())
}

/// Nothing for noise, for a bit that was changed, and for the message of another device.
pub fn open(heard: &[u8], radio_key: &[u8; RADIO_KEY_BYTES]) -> Option<Vec<u8>> {
    let (nonce, sealed) = heard.split_first_chunk::<NONCE_BYTES>()?;
    cipher(radio_key).decrypt(&XNonce::from(*nonce), sealed).ok()
}

fn cipher(radio_key: &[u8; RADIO_KEY_BYTES]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(&Key::from(*radio_key))
}

/// For the refusals: which file, and why.
pub fn read_signed(path: &Path) -> Result<Signed, String> {
    const MOST_BYTES: usize = 20_000;
    let bytes = crate::files::read_small(path, MOST_BYTES)?;
    Signed::from_bytes(&bytes).ok_or_else(|| crate::files::named(path, &"this is no order"))
}
