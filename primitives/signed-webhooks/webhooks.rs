//! Signs the messages that one server sends to another, and refuses those that somebody made up, changed, or kept for later.
//!
//! The headers and what is signed are those of Standard Webhooks (standardwebhooks.com), which many services send.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};

use bitcoin2050_primitives::HmacSha256;

pub const ID_HEADER: &str = "webhook-id";
pub const TIME_HEADER: &str = "webhook-timestamp";
pub const SIGNATURE_HEADER: &str = "webhook-signature";
const SIGNATURE_START: &str = "v1,";
const SECRET_START: &str = "whsec_";
/// A shorter secret can be found by trying them all.
const MIN_SECRET_BYTES: usize = 24;
const MAX_ID_LETTERS: usize = 100;
/// A message that is older was kept by somebody. The two clocks may differ by as much.
pub const TOLERANCE_SECONDS: u64 = 5 * 60;
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// What comes with a message.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Headers {
    /// The same when the message is sent again.
    pub id: String,
    /// In seconds since 1970.
    pub time: String,
    pub signature: String,
}

/// Why a message is not taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    WrongSignature,
    AnotherTime,
    /// It is signed, and its number is not one that we can keep.
    OddId,
}

impl Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::WrongSignature => "the signature is not right",
            Self::AnotherTime => "this message is from another time",
            Self::OddId => "the number of a message is 1 to 100 letters, digits, - and _",
        })
    }
}

/// The secrets shared with one sender. There are two of them while you change the secret.
pub struct Secrets(Vec<Vec<u8>>);

impl Secrets {
    /// One a line, `whsec_…`. The first one signs, and any of them is taken from the other side.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut secrets = Vec::new();
        for (number, line) in (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty()) {
            let secret = line.trim().strip_prefix(SECRET_START).and_then(from_base64);
            let secret = secret.filter(|secret| secret.len() >= MIN_SECRET_BYTES);
            secrets.push(secret.ok_or_else(|| {
                format!("line {number}: a secret is {SECRET_START}, then 32 letters or more")
            })?);
        }
        if secrets.is_empty() { Err("there is no secret".to_owned()) } else { Ok(Self(secrets)) }
    }

    /// Whether the message is from who knows the secret, and of now. `body` must be the bytes received: a JSON read and written again
    /// is no longer what was signed.
    pub fn check(&self, headers: &Headers, body: &[u8], now_seconds: u64) -> Result<(), Refusal> {
        let is_right = |given: &str| {
            let given = given.strip_prefix(SIGNATURE_START).and_then(from_base64);
            given.is_some_and(|given| {
                self.0.iter().any(|secret| hmac_of(secret, headers, body).matches(&given))
            })
        };
        // A sender that changes its secret signs with both, and writes the two signatures side by side.
        if !headers.signature.split(' ').any(is_right) {
            return Err(Refusal::WrongSignature);
        }
        // From here on the headers are true: they are under the signature.
        let time_seconds: u64 = headers.time.parse().map_err(|_| Refusal::AnotherTime)?;
        if time_seconds.abs_diff(now_seconds) > TOLERANCE_SECONDS {
            return Err(Refusal::AnotherTime);
        }
        let is_plain = |letter: u8| letter.is_ascii_alphanumeric() || b"-_".contains(&letter);
        if !(1..=MAX_ID_LETTERS).contains(&headers.id.len()) || !headers.id.bytes().all(is_plain) {
            return Err(Refusal::OddId);
        }
        Ok(())
    }

    /// The headers to send with a message.
    pub fn sign(&self, id: &str, body: &[u8], now_seconds: u64) -> Headers {
        let mut headers =
            Headers { id: id.to_owned(), time: now_seconds.to_string(), ..Headers::default() };
        let signature = self.0.first().map(|secret| hmac_of(secret, &headers, body).finalize());
        headers.signature =
            format!("{SIGNATURE_START}{}", to_base64(&signature.unwrap_or_default()));
        headers
    }
}

/// The number and the time are signed too: nobody can give a new date to an old message.
fn hmac_of(secret: &[u8], headers: &Headers, body: &[u8]) -> HmacSha256 {
    let mut hmac = HmacSha256::new(secret);
    hmac.update(format!("{}.{}.", headers.id, headers.time).as_bytes());
    hmac.update(body);
    hmac
}

/// A secret as this program reads it.
pub fn new_secret() -> Result<String, getrandom::Error> {
    let mut secret = [0; 32];
    getrandom::fill(&mut secret)?;
    Ok(format!("{SECRET_START}{}", to_base64(&secret)))
}

/// Three bytes are four letters (RFC 4648).
fn to_base64(bytes: &[u8]) -> String {
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let bits = (0..3).fold(0, |bits, place| {
            bits << 8 | usize::from(group.get(place).copied().unwrap_or_default())
        });
        for letter in 0..4 {
            let index = bits >> (18 - 6 * letter) & 63;
            text.push(if letter <= group.len() { char::from(BASE64_ALPHABET[index]) } else { '=' });
        }
    }
    text
}

/// `None` for what no program writes: a wrong letter, or a length that is not whole.
fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let mut bits = 0;
        for letter in group {
            bits = bits << 6 | BASE64_ALPHABET.iter().position(|known| known == letter)?;
        }
        let whole = (bits << (6 * (4 - group.len()))).to_be_bytes();
        bytes.extend(&whole[whole.len() - 3..][..group.len() - 1]);
    }
    (to_base64(&bytes).trim_end_matches('=') == text.trim_end_matches('=')).then_some(bytes)
}
