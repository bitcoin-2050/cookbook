//! On board. The device holds three public keys and the number of the last order. It obeys once, never goes back, and says how far it is.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::hex;

use crate::clock::written;
use crate::files::{
    Readers, named, open_lock, read, refuse_if_others_read, replace, with_ending, write_new,
};
use crate::order::{NEEDED, RADIO_KEY_BYTES, Refusal, Signed, Team, open, seal};
use crate::turn::take_turn;

const RADIO_KEY: &str = "radio.key";
/// The name, the number of the last order, then the three keys: all of what changes on board, written in one go.
const MEMORY: &str = "memory";
/// The second copy of the memory: a particle that turns one bit of the first one over does not make the device deaf.
const COPY: &str = ".copy";
/// An empty file that stays: whoever hears for the device holds it.
const LOCK: &str = "lock";

pub struct Device {
    folder: PathBuf,
    pub name: String,
    pub last_number: u64,
    pub team: Team,
    radio_key: [u8; RADIO_KEY_BYTES],
}

/// Why an order is not obeyed. The ground reads it in the next answer; whoever listens reads nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotObeyed {
    /// It does not open: noise, a bit that was changed, another radio key.
    Noise,
    NotSigned(Refusal),
    ForAnotherDevice(String),
    Late {
        until_seconds: u64,
    },
    /// It was obeyed already, or a later one was.
    Behind {
        number: u64,
        last_number: u64,
    },
    Failed(String),
}

impl Display for NotObeyed {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Noise => write!(text, "noise: nothing that was sealed for us"),
            Self::NotSigned(Refusal::BadSignature { operator }) => {
                write!(text, "operator {operator} did not sign this")
            }
            Self::NotSigned(Refusal::TooFewOperators { signed }) => {
                write!(text, "{NEEDED} operators must sign it, and {signed} did")
            }
            Self::ForAnotherDevice(name) => write!(text, "it is for {name}"),
            Self::Late { until_seconds } => {
                write!(text, "it was good until {}", written(*until_seconds))
            }
            Self::Behind { number, last_number } => {
                write!(text, "it is order {number}, and the last one was {last_number}")
            }
            Self::Failed(why) => write!(text, "{why}"),
        }
    }
}

impl Device {
    /// On the ground, before it leaves.
    pub fn make(folder: &Path, name: &str, team: Team) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        let mut radio_key = [0; RADIO_KEY_BYTES];
        getrandom::fill(&mut radio_key).map_err(|error| error.to_string())?;
        write_new(&folder.join(RADIO_KEY), Readers::OwnerOnly, |file| {
            std::io::Write::write_all(file, &radio_key)
        })?;
        let device = Self {
            folder: folder.to_owned(),
            name: name.to_owned(),
            last_number: 0,
            team,
            radio_key,
        };
        device.remember()?;
        Ok(device)
    }

    pub fn wake(folder: &Path) -> Result<Self, String> {
        let radio_key = read_radio_key(&folder.join(RADIO_KEY))?;
        let (name, last_number, team) = memory_of(folder)?;
        Ok(Self { folder: folder.to_owned(), name, last_number, team, radio_key })
    }

    /// Hears something on the radio. Gives what to do, once, after it is written that it is done: a device that restarts in the middle of an
    /// order does not begin it again.
    pub fn hear(&mut self, heard: &[u8], now_seconds: u64) -> Result<String, NotObeyed> {
        let message = open(heard, &self.radio_key).ok_or(NotObeyed::Noise)?;
        let signed = Signed::from_bytes(&message).ok_or(NotObeyed::Noise)?;
        // Two programs that hear the same signal would both obey it: one at a time, and what the other one has done counts.
        let _alone = hold(&self.folder).map_err(NotObeyed::Failed)?;
        (self.name, self.last_number, self.team) =
            memory_of(&self.folder).map_err(NotObeyed::Failed)?;
        signed.check(&self.team).map_err(NotObeyed::NotSigned)?;
        let order = &signed.order;
        if order.device != self.name {
            return Err(NotObeyed::ForAnotherDevice(order.device.clone()));
        }
        if order.number <= self.last_number {
            let (number, last_number) = (order.number, self.last_number);
            return Err(NotObeyed::Behind { number, last_number });
        }
        if now_seconds >= order.until_seconds {
            return Err(NotObeyed::Late { until_seconds: order.until_seconds });
        }
        self.last_number = order.number;
        if let Some((operator, key)) = order.as_new_key() {
            self.team[operator] = key;
        }
        self.remember().map_err(NotObeyed::Failed)?;
        Ok(order.text.clone())
    }

    /// Said at each pass: the ground sees which orders were lost, and sends them again.
    pub fn say_where_it_is(&self) -> Result<Vec<u8>, String> {
        seal(format!("{} {}", self.name, self.last_number).as_bytes(), &self.radio_key)
    }

    /// The copy first: it is never behind the other one.
    fn remember(&self) -> Result<(), String> {
        let keys: String = self.team.iter().map(|key| hex::encode(key) + "\n").collect();
        let text = format!("{}\n{}\n{keys}", self.name, self.last_number);
        let sum = hex::encode(&bitcoin2050_primitives::Sha256::digest(text.as_bytes()));
        let path = self.folder.join(MEMORY);
        for path in [with_ending(&path, COPY), path] {
            replace(&path, Readers::OwnerOnly, format!("{text}{sum}\n").as_bytes())
                .map_err(|error| named(&path, &error))?;
        }
        Ok(())
    }
}

/// The first copy that is whole.
fn memory_of(folder: &Path) -> Result<(String, u64, Team), String> {
    let memory = folder.join(MEMORY);
    memory_in(&memory)
        .or_else(|| memory_in(&with_ending(&memory, COPY)))
        .ok_or_else(|| named(&memory, &"both copies are damaged"))
}

/// Until this goes away. A program that was killed holds nothing any more.
fn hold(folder: &Path) -> Result<File, String> {
    let lock = folder.join(LOCK);
    let alone = open_lock(&lock).map_err(|error| named(&lock, &error))?;
    if !take_turn(&alone).map_err(|error| named(&lock, &error))? {
        return Err(named(folder, &"another program hears for this device"));
    }
    Ok(alone)
}

/// The name, the number and the keys, if not one bit of them has changed.
fn memory_in(path: &Path) -> Option<(String, u64, Team)> {
    let text = String::from_utf8(read(path).ok()?).ok()?;
    let (content, sum) = text.trim_end().rsplit_once('\n')?;
    let content = format!("{content}\n");
    if hex::encode(&bitcoin2050_primitives::Sha256::digest(content.as_bytes())) != sum {
        return None;
    }
    let mut lines = content.lines();
    let (name, number) = (lines.next()?.to_owned(), lines.next()?.parse().ok()?);
    let keys: Option<Vec<_>> = lines.map(|key| hex::decode(key).ok()?.try_into().ok()).collect();
    Some((name, number, keys?.try_into().ok()?))
}

pub fn read_radio_key(path: &Path) -> Result<[u8; RADIO_KEY_BYTES], String> {
    let key = read(path)?.try_into().map_err(|_| named(path, &"this is no radio key"))?;
    refuse_if_others_read(path, "key")?;
    Ok(key)
}

/// On the ground: what the device said of itself.
pub fn where_it_is(heard: &[u8], radio_key: &[u8; RADIO_KEY_BYTES]) -> Option<(String, u64)> {
    let said = String::from_utf8(open(heard, radio_key)?).ok()?;
    let (name, number) = said.rsplit_once(' ')?;
    Some((name.to_owned(), number.parse().ok()?))
}
