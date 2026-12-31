//! The six digits that a phone shows, and that change every thirty seconds (RFC 6238).

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_primitives::{Sha256, hex, sha1};

const SECONDS_PER_CODE: u64 = 30;
const CODE_LIMIT: u32 = 1_000_000;
/// The clock of a phone may be late or early by one code.
const TOLERATED_CODES: u64 = 1;
/// The size that RFC 4226 advises.
const SECRET_BYTES: usize = 20;
const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// For the day when the phone is lost: codes on paper, too long for anybody to try them all.
const PAPER_CODES: usize = 10;
const PAPER_CODE_BYTES: usize = 8;

/// So many wrong codes are a mistake; one more is somebody who tries them all.
const FREE_MISTAKES: u32 = 5;
/// What each wrong code costs from then on, twice as much each time, up to an hour or so.
const FIRST_WAIT_SECONDS: u64 = 30;
const MOST_DOUBLINGS: u32 = 7;

/// What SHA-1 takes at once, and the two marks of an HMAC (RFC 2104).
const HMAC_BLOCK_BYTES: usize = 64;
const INNER_MARK: u8 = 0x36;
const OUTER_MARK: u8 = 0x5c;

/// What the server keeps for one person: as secret as a password. Keep it with the account, and write it again after each answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    secret: [u8; SECRET_BYTES],
    /// The number of the last code used, and 0 before the first.
    last_used: u64,
    /// Wrong codes since the last right one.
    mistakes: u32,
    closed_until_seconds: u64,
    /// The SHA-256 of each code on paper that did not serve yet.
    paper_codes: Vec<[u8; 32]>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Welcome,
    Wrong,
    /// Each code opens once: whoever read it over a shoulder comes too late.
    UsedAlready,
    /// Too many wrong codes: no code is looked at for that long.
    Wait {
        seconds: u64,
    },
}

impl Login {
    pub fn new() -> Result<Self, getrandom::Error> {
        let mut secret = [0; SECRET_BYTES];
        getrandom::fill(&mut secret)?;
        let paper_codes = Vec::new();
        Ok(Self { secret, last_used: 0, mistakes: 0, closed_until_seconds: 0, paper_codes })
    }

    /// Ten codes to print, each good once. Those of before are worth nothing any more, and nobody can show these a second time.
    pub fn new_paper_codes(&mut self) -> Result<Vec<String>, getrandom::Error> {
        let mut drawn = [[0; PAPER_CODE_BYTES]; PAPER_CODES];
        getrandom::fill(drawn.as_flattened_mut())?;
        let codes: Vec<String> = drawn.iter().map(|bytes| hex::encode(bytes)).collect();
        self.paper_codes = codes.iter().map(|code| Sha256::digest(code.as_bytes())).collect();
        Ok(codes)
    }

    /// Judges the code that a person types at that time, counted from 1970.
    pub fn answer(&mut self, typed: &str, time_seconds: u64) -> Answer {
        let left_to_wait = self.closed_until_seconds.saturating_sub(time_seconds);
        if left_to_wait > 0 {
            return Answer::Wait { seconds: left_to_wait };
        }
        let typed: String = typed.split_whitespace().collect(); // a phone shows `492 039`
        let on_paper = Sha256::digest(typed.to_ascii_lowercase().as_bytes());
        if let Some(place) = self.paper_codes.iter().position(|code| *code == on_paper) {
            self.paper_codes.remove(place);
            self.mistakes = 0;
            return Answer::Welcome;
        }
        let now = time_seconds / SECONDS_PER_CODE;
        let mut numbers = now.saturating_sub(TOLERATED_CODES)..=now + TOLERATED_CODES;
        match numbers.find(|number| typed == code_of(&self.secret, *number)) {
            Some(number) if number <= self.last_used => Answer::UsedAlready,
            Some(number) => {
                (self.last_used, self.mistakes) = (number, 0);
                Answer::Welcome
            }
            None => {
                self.mistakes = self.mistakes.saturating_add(1);
                if let Some(more) = self.mistakes.checked_sub(FREE_MISTAKES) {
                    let wait_seconds = FIRST_WAIT_SECONDS << more.min(MOST_DOUBLINGS);
                    self.closed_until_seconds = time_seconds + wait_seconds;
                }
                Answer::Wrong
            }
        }
    }

    /// Ends the wait, once the password is a new one. A code that was used stays used.
    pub fn reopen(&mut self) {
        (self.mistakes, self.closed_until_seconds) = (0, 0);
    }

    /// What the phone shows at that time.
    pub fn code_at(&self, time_seconds: u64) -> String {
        code_of(&self.secret, time_seconds / SECONDS_PER_CODE)
    }

    /// What the phone reads, once shown as a QR code.
    pub fn link(&self, service: &str, account: &str) -> String {
        let (service, account) = (escaped(service), escaped(account));
        let secret = base32(&self.secret);
        format!("otpauth://totp/{service}:{account}?secret={secret}&issuer={service}")
    }

    /// One line, for a file or for the column of a table.
    pub fn to_text(&self) -> String {
        let Self { secret, last_used, mistakes, closed_until_seconds, paper_codes } = self;
        let mut text =
            format!("{} {last_used} {mistakes} {closed_until_seconds}", hex::encode(secret));
        for code in paper_codes {
            text.push(' ');
            text.push_str(&hex::encode(code));
        }
        text
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let [secret, last_used, mistakes, closed_until_seconds, paper_codes @ ..] =
            words.as_slice()
        else {
            return None;
        };
        let paper_codes = paper_codes.iter().map(|code| hex::decode(code).ok()?.try_into().ok());
        Some(Self {
            secret: hex::decode(secret).ok()?.try_into().ok()?,
            last_used: last_used.parse().ok()?,
            mistakes: mistakes.parse().ok()?,
            closed_until_seconds: closed_until_seconds.parse().ok()?,
            paper_codes: paper_codes.collect::<Option<_>>()?,
        })
    }
}

/// The code number `number` of a secret, counted from 1970 (RFC 4226, section 5.3).
fn code_of(secret: &[u8; SECRET_BYTES], number: u64) -> String {
    let hash = hmac_sha1(secret, &number.to_be_bytes());
    let start = usize::from(hash[19] % 16);
    let word = u32::from_be_bytes([hash[start], hash[start + 1], hash[start + 2], hash[start + 3]]);
    format!("{:06}", (word & 0x7fff_ffff) % CODE_LIMIT)
}

/// SHA-1 no longer protects a file, and still does here: what makes it weak needs to choose the message and its hash.
fn hmac_sha1(secret: &[u8; SECRET_BYTES], message: &[u8]) -> [u8; 20] {
    let mut key = [0; HMAC_BLOCK_BYTES];
    key[..SECRET_BYTES].copy_from_slice(secret);
    let inner = sha1(&[&key.map(|byte| byte ^ INNER_MARK), message].concat());
    sha1(&[&key.map(|byte| byte ^ OUTER_MARK)[..], &inner].concat())
}

/// Five bits a letter, as phones want it (RFC 4648). Twenty bytes are thirty-two letters, without a rest.
fn base32(secret: &[u8; SECRET_BYTES]) -> String {
    let mut text = String::new();
    for group in secret.as_chunks::<5>().0 {
        let bits = group.iter().fold(0_u64, |bits, byte| bits << 8 | u64::from(*byte));
        for letter in (0..8).rev() {
            let index = usize::try_from(bits >> (5 * letter) & 31).unwrap_or_default();
            text.push(char::from(BASE32_ALPHABET[index]));
        }
    }
    text
}

/// A name as a link may hold it: `Mary Lee` becomes `Mary%20Lee`.
fn escaped(name: &str) -> String {
    let mut text = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~@".contains(&byte) {
            text.push(char::from(byte));
        } else {
            text.extend(['%', digit(byte / 16), digit(byte % 16)]);
        }
    }
    text
}

fn digit(value: u8) -> char {
    char::from_digit(value.into(), 16).unwrap_or_default().to_ascii_uppercase()
}
