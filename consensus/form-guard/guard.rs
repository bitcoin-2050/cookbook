//! Asks for a little work before it takes a message: nothing for a person, a lot for who sends thousands.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::VecDeque;
use std::fmt;
use std::net::IpAddr;
use std::num::NonZeroU64;

use bitcoin2050_consensus::{
    NetworkParameters, U256, check_proof_of_work_of_hash, derive_target, encode_compact,
};
use bitcoin2050_primitives::{BlockHash, Hash256, HmacSha256, hex};

/// The tries that a message costs on average: a second or two in a browser.
pub const TRIES: u64 = 1 << 16;
/// Past that many messages of one visitor in a minute, each one costs them twice as much, then four times, and so on. The others pay
/// nothing more.
const CALM_FROM_ONE_VISITOR: usize = 3;
/// The same for those of everybody together: a flood may come from a thousand places.
const CALM_FROM_ALL: usize = 60;
/// Such a flood makes honest people wait too: sixteen times as long, and not more.
pub const MAX_DOUBLINGS: usize = 4;
/// A question that waited longer is no longer good.
const LIFE_OF_A_QUESTION_SECONDS: u64 = 600;
const SECRET_BYTES: usize = 32;
/// These rules take the easiest work: one hash out of two is enough. What we ask is up to us.
const RULES: NetworkParameters = NetworkParameters::REGTEST;

pub struct Guard {
    /// What makes a question ours. Nothing is kept for those who only ask: a robot cannot fill our memory.
    secret: [u8; SECRET_BYTES],
    asked: u64,
    /// The messages taken, for as long as somebody could send one again.
    taken: VecDeque<Taken>,
}

struct Taken {
    time: u64,
    /// What we signed of its question, and not the seal, that capitals write as well: it would be another question at each time.
    signed: String,
    visitor: String,
}

/// A question that we did ask.
struct Ours<'text> {
    signed: &'text str,
    asked_at: u64,
    bits: u32,
}

/// What the browser works on.
pub struct Question {
    pub text: String,
    /// The hash of the message must not be above this number.
    pub target: U256,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Unreadable,
    /// The page asks for a message, and a robot does not look at the page.
    Empty,
    NotOurQuestion,
    TooLate,
    SentAlready,
    WithoutItsWork,
    /// Many messages came since this question was asked: the work that it wanted is no longer enough.
    PriceWentUp,
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unreadable => "a question, a number and a message are expected",
            Self::Empty => "there is no word in this message",
            Self::NotOurQuestion => "this server did not ask that question",
            Self::TooLate => "this question is too old: ask for another one",
            Self::SentAlready => "this message was sent already",
            Self::WithoutItsWork => "the work was not done",
            Self::PriceWentUp => "many messages are coming: ask for another question",
        })
    }
}

impl Guard {
    pub fn new() -> Result<Self, getrandom::Error> {
        let mut secret = [0; SECRET_BYTES];
        getrandom::fill(&mut secret)?;
        Ok(Self::with_secret(secret))
    }

    pub fn with_secret(secret: [u8; SECRET_BYTES]) -> Self {
        Self { secret, asked: 0, taken: VecDeque::new() }
    }

    /// Something to work on, for a page that is about to send a message. `now` is in seconds, and `address` that of the visitor.
    pub fn question(&mut self, now: u64, address: &str) -> Question {
        let bits = self.bits(now, address);
        self.asked += 1;
        let question = format!("{}.{now}.{bits:08x}", self.asked);
        let seal = hex::encode(&HmacSha256::digest(&self.secret, question.as_bytes()));
        let target = target_of(bits).unwrap_or_default();
        Question { text: format!("{question}.{seal}"), target }
    }

    /// The message of `stamped`, once its work was checked: one hash. `stamped` is the question, a number and the message, with a space
    /// between them.
    pub fn take<'text>(
        &mut self,
        stamped: &'text str,
        now: u64,
        address: &str,
    ) -> Result<&'text str, Refusal> {
        let mut parts = stamped.splitn(3, ' ');
        let (Some(question), Some(_number), Some(message)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(Refusal::Unreadable);
        };
        if message.trim().is_empty() {
            return Err(Refusal::Empty);
        }
        let Ours { signed, asked_at, bits } =
            self.read_question(question).ok_or(Refusal::NotOurQuestion)?;
        if asked_at + LIFE_OF_A_QUESTION_SECONDS < now {
            return Err(Refusal::TooLate);
        }
        if self.taken.iter().any(|taken| taken.signed == signed) {
            return Err(Refusal::SentAlready);
        }
        check_proof_of_work_of_hash(stamp_of(stamped), bits, &RULES)
            .map_err(|_| Refusal::WithoutItsWork)?;
        // The price is that of now. Without this, a robot asks for a thousand questions while they are cheap, and answers them all.
        if target_of(bits) > target_of(self.bits(now, address)) {
            return Err(Refusal::PriceWentUp);
        }
        self.taken.retain(|taken| taken.time + LIFE_OF_A_QUESTION_SECONDS >= now);
        let (signed, visitor) = (signed.to_owned(), visitor_at(address));
        self.taken.push_back(Taken { time: now, signed, visitor });
        Ok(message)
    }

    /// The tries that a message costs this visitor now. More messages, more work: a flood pays for itself.
    pub fn price(&self, now: u64, address: &str) -> NonZeroU64 {
        let visitor = visitor_at(address);
        let last_minute = || self.taken.iter().rev().take_while(|taken| taken.time + 60 > now);
        let theirs = last_minute().filter(|taken| taken.visitor == visitor).count();
        let doublings = theirs / CALM_FROM_ONE_VISITOR + last_minute().count() / CALM_FROM_ALL;
        NonZeroU64::new(TRIES << doublings.min(MAX_DOUBLINGS)).unwrap_or(NonZeroU64::MIN)
    }

    /// The same, as a block says how hard it was to find.
    fn bits(&self, now: u64, address: &str) -> u32 {
        encode_compact(U256::MAX.checked_div_u64(self.price(now, address)).unwrap_or(U256::MAX))
    }

    /// Nothing when this server did not write it.
    fn read_question<'text>(&self, question: &'text str) -> Option<Ours<'text>> {
        let (signed, seal) = question.rsplit_once('.')?;
        let mut expected = HmacSha256::new(&self.secret);
        expected.update(signed.as_bytes());
        if !expected.matches(&hex::decode(seal).ok()?) {
            return None;
        }
        let mut fields = signed.split('.').skip(1);
        let asked_at = fields.next()?.parse().ok()?;
        Some(Ours { signed, asked_at, bits: u32::from_str_radix(fields.next()?, 16).ok()? })
    }
}

/// One subscriber has all the IPv6 addresses that share these first 64 bits. A server that listens to both kinds writes an address of IPv4 in the form of IPv6,
/// `::ffff:198.51.100.7`: read as such, all of them would be one visitor.
fn visitor_at(address: &str) -> String {
    match address.parse().map(|address: IpAddr| address.to_canonical()) {
        Ok(IpAddr::V6(address)) => format!("{:?}", &address.segments()[..4]),
        Ok(IpAddr::V4(address)) => address.to_string(),
        Err(_) => address.to_owned(),
    }
}

fn target_of(bits: u32) -> Option<U256> {
    derive_target(bits, &RULES).ok()
}

/// The hash of everything that is sent: the work done for one message is worth nothing for another.
fn stamp_of(stamped: &str) -> BlockHash {
    BlockHash::from_hash(Hash256::double_sha256(stamped.as_bytes()))
}

/// What the page does in the browser: tries numbers, until the hash is low enough.
pub fn stamped(question: &Question, message: &str) -> String {
    let mut number = 0_u64;
    loop {
        let stamped = format!("{} {number} {message}", question.text);
        let hash = stamp_of(&stamped);
        if U256::from_little_endian_bytes(*hash.as_hash().as_bytes()) <= question.target {
            return stamped;
        }
        number += 1;
    }
}
