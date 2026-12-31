//! Who had an exhibit since the day it was taken. Each act is a line that two people sign, and it holds every line before it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fmt::{self, Display};
use std::fs;
use std::path::Path;
use std::time::Duration;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

use crate::files::{named, read_small};
use crate::journal::{DIGEST_CHARACTERS, FIRST_LINE, Journal, next_digest};
use crate::keys::{PUBLIC_KEY_BYTES, read_public_key};

/// Ties a signature to the logs of this program, so that it is worth nothing anywhere else. Write your own.
const CONTEXT: &[u8] = b"custody log of my-laboratory v1";
/// How long to wait for another program that writes in the same log.
const PATIENCE: Duration = Duration::from_secs(10);
/// An act takes 23 KB with its two signatures: this holds twenty thousand of them.
const MOST_LOG_BYTES: usize = 512 << 20;
const MOST_NAME_BYTES: usize = 60;
const EVENT: &str = "event ";
const NO_CONTENT: &str = "-";
const PUBLIC_KEY: &str = "public";

pub type Digest = [u8; 32];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The first act of an exhibit: an officer takes it, somebody else sees it.
    Taken,
    /// From the one who has it to another person.
    Handed,
    /// The one who has it breaks the seal of the bag, somebody else sees it.
    Opened,
    /// The last act: it leaves, and nobody signs for it any more.
    Returned,
}

const KINDS: [(Kind, &str); 4] = [
    (Kind::Taken, "taken"),
    (Kind::Handed, "handed"),
    (Kind::Opened, "opened"),
    (Kind::Returned, "returned"),
];

impl Kind {
    pub fn of(word: &str) -> Option<Self> {
        KINDS.iter().find(|(_, name)| *name == word).map(|(kind, _)| *kind)
    }

    fn word(self) -> &'static str {
        KINDS.iter().find(|(kind, _)| *kind == self).map_or("", |(_, word)| word)
    }
}

/// What two people did. Both sign all of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Act {
    pub kind: Kind,
    pub exhibit: String,
    pub time_seconds: u64,
    /// The one who has the exhibit when the act begins, or who takes it.
    pub holder: String,
    /// The one who receives it, or who sees what the holder does.
    pub other: String,
    /// The SHA-256 of what is inside, a copy of the memory of a telephone for example. Only when somebody looked.
    pub content: Option<Digest>,
}

impl Act {
    fn text(&self) -> String {
        let content = self.content.map_or(NO_CONTENT.to_owned(), |digest| hex::encode(&digest));
        let Self { kind, exhibit, time_seconds, holder, other, .. } = self;
        format!("{} {exhibit} {time_seconds} {holder} {other} {content}", kind.word())
    }

    /// An act, then its two signatures.
    fn from_line(line: &str) -> Option<(Self, [Vec<u8>; 2])> {
        let words: Vec<&str> = line.split(' ').collect();
        let [kind, exhibit, time, holder, other, content, first, second] = words[..] else {
            return None;
        };
        let content = match content {
            NO_CONTENT => None,
            digits => Some(hex::decode(digits).ok()?.try_into().ok()?),
        };
        let act = Self {
            kind: Kind::of(kind)?,
            exhibit: exhibit.to_owned(),
            time_seconds: time.parse().ok()?,
            holder: holder.to_owned(),
            other: other.to_owned(),
            content,
        };
        Some((act, [hex::decode(first).ok()?, hex::decode(second).ok()?]))
    }
}

impl Display for Act {
    fn fmt(&self, line: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { kind, exhibit, holder, other, .. } = self;
        write!(line, "{exhibit} ")?;
        match kind {
            Kind::Taken => write!(line, "taken by {holder}, {other} saw it"),
            Kind::Handed => write!(line, "handed by {holder} to {other}"),
            Kind::Opened => write!(line, "opened by {holder}, {other} saw it"),
            Kind::Returned => write!(line, "returned by {holder}, {other} saw it"),
        }
    }
}

/// The public keys that you know, by the name of each person. Never those that a log would bring with it.
pub struct People(BTreeMap<String, [u8; PUBLIC_KEY_BYTES]>);

impl People {
    /// One file for each person: `ana.public`.
    pub fn in_folder(folder: &Path) -> Result<Self, String> {
        let mut people = BTreeMap::new();
        for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
            let path = entry.map_err(|error| named(folder, &error))?.path();
            if path.extension().is_none_or(|ending| ending != PUBLIC_KEY) {
                continue;
            }
            let name = path.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
            check_name("a person", name).map_err(|why| named(&path, &why))?;
            people.insert(name.to_owned(), read_public_key(&path)?);
        }
        Ok(Self(people))
    }

    fn check(&self, name: &str, signed: &[u8], signature: &[u8]) -> Result<(), String> {
        let key = self.0.get(name).ok_or_else(|| format!("{name} is nobody that you know"))?;
        let verified = verify(signed, signature, CONTEXT, key);
        verified.map(drop).map_err(|_| format!("{name} did not sign this"))
    }
}

/// Where an exhibit is, and what it held on the first day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exhibit {
    /// Nobody once it was returned.
    pub holder: Option<String>,
    pub first_content: Option<Digest>,
}

/// The acts, each checked against those before it.
#[derive(Default)]
pub struct Custody {
    pub acts: Vec<Act>,
    /// The seal of the log after each act.
    pub seals: Vec<Digest>,
    pub exhibits: BTreeMap<String, Exhibit>,
}

impl Custody {
    /// Whether this act can come after the others, whoever signs it.
    fn accepts(&self, act: &Act) -> Result<(), String> {
        for (what, name) in
            [("an exhibit", &act.exhibit), ("a person", &act.holder), ("a person", &act.other)]
        {
            check_name(what, name)?;
        }
        if act.holder == act.other {
            return Err(format!("an act takes two people, and {} is alone", act.holder));
        }
        if act.content.is_some() != matches!(act.kind, Kind::Taken | Kind::Opened) {
            return Err("the content is told when somebody sees it, and only then".to_owned());
        }
        if self.acts.last().is_some_and(|last| act.time_seconds < last.time_seconds) {
            return Err("it is dated before the last act: put the clock right first".to_owned());
        }
        let exhibit = &act.exhibit;
        match (act.kind, self.exhibits.get(exhibit)) {
            (Kind::Taken, None) => Ok(()),
            (Kind::Taken, Some(_)) => Err(format!("{exhibit} was taken already")),
            (_, None) => Err(format!("{exhibit} was never taken")),
            (_, Some(Exhibit { holder: None, .. })) => Err(format!("{exhibit} was returned")),
            (_, Some(Exhibit { holder: Some(holder), .. })) if *holder != act.holder => {
                Err(format!("{exhibit} is with {holder}, not with {}", act.holder))
            }
            _ => Ok(()),
        }
    }

    fn follow(&mut self, act: Act, seal: Digest) {
        let first_content = act.content;
        let place = self.exhibits.entry(act.exhibit.clone());
        let exhibit = place.or_insert(Exhibit { holder: None, first_content });
        exhibit.holder = match act.kind {
            Kind::Handed => Some(act.other.clone()),
            Kind::Taken | Kind::Opened => Some(act.holder.clone()),
            Kind::Returned => None,
        };
        self.acts.push(act);
        self.seals.push(seal);
    }

    /// Whether what somebody saw in this act is what the exhibit held on the first day. Nothing for an act where nobody looked.
    pub fn is_the_first_content(&self, act: &Act) -> Option<bool> {
        let first = self.exhibits.get(&act.exhibit)?.first_content;
        act.content.map(|content| Some(content) == first)
    }

    /// Reads every line, and believes none: the order, the two signatures of each act, and that the one who gives is the one who had it.
    fn read(log: &[u8], people: &People) -> Result<Self, String> {
        let lines = log.strip_prefix(FIRST_LINE.as_bytes()).ok_or("this is no custody log")?;
        let mut custody = Self::default();
        let mut before = Sha256::digest(FIRST_LINE.as_bytes());
        for (number, line) in (1..).zip(lines.split_inclusive(|letter| *letter == b'\n')) {
            let refused = |why: &str| format!("act {number}: {why}");
            let line = line.strip_suffix(b"\n").ok_or_else(|| refused("it was cut"))?;
            let (digits, rest) = line
                .split_at_checked(DIGEST_CHARACTERS)
                .ok_or_else(|| refused("it is too short"))?;
            let seal = next_digest(&before, rest);
            if digits != hex::encode(&seal).as_bytes() {
                return Err(refused("it was changed, or an act was added or removed before it"));
            }
            let text =
                str::from_utf8(rest).ok().and_then(|rest| rest.trim_start().strip_prefix(EVENT));
            let (act, signatures) =
                text.and_then(Act::from_line).ok_or_else(|| refused("this is no act"))?;
            custody.accepts(&act).map_err(|why| refused(&why))?;
            let signed = what_is_signed(&before, &act);
            for (name, signature) in [&act.holder, &act.other].into_iter().zip(&signatures) {
                people.check(name, &signed, signature).map_err(|why| refused(&why))?;
            }
            custody.follow(act, seal);
            before = seal;
        }
        Ok(custody)
    }
}

/// The place in the log is signed too: an act that was signed for one place is good at no other.
fn what_is_signed(before: &Digest, act: &Act) -> Vec<u8> {
    [before.as_slice(), act.text().as_bytes()].concat()
}

/// A name is written with letters that everybody reads the same way: no space, no invisible letter, no twin from another alphabet.
fn check_name(what: &str, name: &str) -> Result<(), String> {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);
    if name.is_empty() || name.len() > MOST_NAME_BYTES || !name.chars().all(is_plain) {
        return Err(format!("{name:?}: {what} is written with letters, digits, - _ and ."));
    }
    Ok(())
}

/// A log to write in, held until it is dropped.
pub struct Log {
    journal: Journal,
    people: People,
    pub custody: Custody,
}

impl Log {
    /// Opens the log, or begins one, and checks all of it.
    pub fn open(path: &Path, people: People) -> Result<Self, String> {
        let journal = Journal::open(path, PATIENCE)?;
        let custody = Custody::read(&read_small(path, MOST_LOG_BYTES)?, &people)
            .map_err(|why| named(path, &why))?;
        Ok(Self { journal, people, custody })
    }

    /// Adds an act that both people sign, and gives the seal to write in the minutes. It is on the disk before you are told.
    pub fn add(
        &mut self,
        act: Act,
        holder_key: &SecretKey,
        other_key: &SecretKey,
    ) -> Result<Digest, String> {
        self.custody.accepts(&act)?;
        let signed = what_is_signed(&self.journal.digest(), &act);
        let mut line = act.text();
        for (name, key) in [(&act.holder, holder_key), (&act.other, other_key)] {
            let signature = sign_stateless(&signed, CONTEXT, key, None);
            let signature = signature.map_err(|error| error.to_string())?;
            // The key may be that of somebody else, under a name that they borrow.
            self.people.check(name, &signed, signature.as_bytes())?;
            line = format!("{line} {}", hex::encode(signature.as_bytes()));
        }
        self.journal.add(&line)?;
        let seal = self.journal.digest();
        self.custody.follow(act, seal);
        Ok(seal)
    }
}

/// Checks a log that somebody shows you, with the keys that you know and the seal that is in the minutes. Gives the acts, and which one
/// the seal is that of: those that come after it were added since.
pub fn check(path: &Path, people: &People, seal: &Digest) -> Result<(Custody, usize), String> {
    // Read once: what is checked is what is told, even when the disk belongs to somebody else.
    let log = read_small(path, MOST_LOG_BYTES)?;
    let custody = Custody::read(&log, people).map_err(|why| named(path, &why))?;
    let place = custody.seals.iter().position(|one| one == seal);
    let place = place.ok_or_else(|| {
        named(path, &"the act of your seal is not here: the end was cut, or this is another log")
    })?;
    Ok((custody, place + 1))
}
