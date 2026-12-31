//! At the command post, and in every radio: opens the messages of the team, and puts the reports together again. It needs no operating
//! system either.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use bitcoin2050_zstd::{DecodeError, Decoder, DecoderLimits, Dictionary};

use crate::device::{HEADER_BYTES, LARGEST_TEXT_BYTES};
use crate::sealed::{Opener, Refusal, Saved, number_of};

/// The four bytes that start every zstd frame, and that the radio does not carry.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
/// How many reports of one radio may lack a part. One more, and the oldest goes: `incomplete` has told it for long.
const MOST_INCOMPLETE: usize = 8;

/// A report that is whole.
#[derive(Debug, PartialEq, Eq)]
pub struct Heard {
    pub who: u8,
    pub report: String,
    /// Newer ones came before it. It took a long way across the mesh, or somebody kept it back.
    pub is_late: bool,
}

/// A report that lacks a part.
#[derive(Debug, PartialEq, Eq)]
pub struct Incomplete {
    pub who: u8,
    /// What came of it, with `[…]` where a part is missing.
    pub report: String,
}

/// Why nothing is shown.
#[derive(Debug, PartialEq, Eq)]
pub enum NotShown {
    /// Nobody of this mission, or somebody whose radio was lost.
    Unknown,
    Refused(Refusal),
    /// The radio holds another `words.txt`.
    OtherWords(DecodeError),
}

struct Radio {
    opener: Opener,
    /// The reports that are not whole yet, by the number of their first message.
    waiting: BTreeMap<u32, Parts>,
}

#[derive(Default)]
struct Parts {
    count: u8,
    texts: BTreeMap<u8, Vec<u8>>,
}

impl Parts {
    /// The same report, as far as it came: somebody said it again.
    fn are_in(&self, whole: &Self) -> bool {
        let is_there = |(place, text)| whole.texts.get(place) == Some(text);
        self.count == whole.count && self.texts.iter().all(is_there)
    }

    fn text(&self) -> String {
        let missing = "[…]".as_bytes().to_vec();
        let parts = (0..self.count).map(|place| self.texts.get(&place).unwrap_or(&missing));
        let text: Vec<u8> = parts.flatten().copied().collect();
        String::from_utf8_lossy(&text).into_owned()
    }
}

pub struct Listener {
    decoder: Decoder,
    words: Dictionary,
    team: BTreeMap<u8, Radio>,
    /// How it listens to each one of the team.
    opener: fn(Saved) -> Opener,
}

impl Listener {
    /// In a radio.
    pub fn new(words: &str) -> Self {
        Self {
            decoder: Decoder::new(DecoderLimits::for_output(LARGEST_TEXT_BYTES as u64)),
            words: Dictionary::raw_content(words.as_bytes()),
            team: BTreeMap::new(),
            opener: Opener::new,
        }
    }

    /// On a computer: it takes a message however late it is.
    pub fn at_home(words: &str) -> Self {
        Self { opener: Opener::at_home, ..Self::new(words) }
    }

    /// Before the mission: a radio of the team. `saved` is what the key of this radio starts with, or what `saved` gave before a restart.
    pub fn add(&mut self, who: u8, saved: Saved) {
        self.team.insert(who, Radio { opener: (self.opener)(saved), waiting: BTreeMap::new() });
    }

    /// A radio that was lost. Nothing that comes from it is shown any more.
    pub fn forget(&mut self, who: u8) {
        self.team.remove(&who);
    }

    /// Gives a report once all its parts are here. In a mesh the same message comes by several ways: it is read once.
    pub fn receive(&mut self, message: &[u8]) -> Result<Option<Heard>, NotShown> {
        let (who, sealed) = message.split_first().ok_or(NotShown::Unknown)?;
        let radio = self.team.get_mut(who).ok_or(NotShown::Unknown)?;
        let content = match radio.opener.open(sealed) {
            Ok(content) => content,
            Err(Refusal::AlreadySeen) => return Ok(None),
            Err(refusal) => return Err(NotShown::Refused(refusal)),
        };
        let number = number_of(sealed).map_err(NotShown::Refused)?;
        let Some((header, packed)) = content.split_first_chunk::<HEADER_BYTES>() else {
            return Ok(None);
        };
        let [part, count] = *header;
        let mut text = Vec::new();
        self.decoder
            .decompress_into(&[&MAGIC, packed].concat(), Some(&self.words), &mut text)
            .map_err(NotShown::OtherWords)?;

        let first = number.saturating_sub(u32::from(part));
        let mut parts = radio.waiting.remove(&first).unwrap_or_default();
        parts.count = count;
        parts.texts.insert(part, text);
        if parts.texts.len() < usize::from(count) {
            radio.waiting.insert(first, parts);
            if radio.waiting.len() > MOST_INCOMPLETE {
                radio.waiting.pop_first();
            }
            return Ok(None);
        }
        // They said it again: the first time, that lacked a part, is not waited for any more.
        radio.waiting.retain(|_, other| !other.are_in(&parts));
        let is_late = radio.opener.next_number() > first.saturating_add(count.into());
        Ok(Some(Heard { who: *who, report: parts.text(), is_late }))
    }

    /// The reports that lack a part. Show what came of them, and ask to say them again: once one is whole, it is not here any more.
    pub fn incomplete(&self) -> impl Iterator<Item = Incomplete> + '_ {
        self.team.iter().flat_map(|(who, radio)| {
            radio.waiting.values().map(|parts| Incomplete { who: *who, report: parts.text() })
        })
    }

    /// They said it in other words: what this radio said before and that lacks a part is not waited for any more.
    pub fn set_aside(&mut self, who: u8) {
        if let Some(radio) = self.team.get_mut(&who) {
            radio.waiting.clear();
        }
    }

    /// How many messages of this radio did not come, before the last one that did: ask whether they said something. A radio that starts again
    /// leaves out up to fifteen numbers, that count here too.
    pub fn unheard(&self, who: u8) -> u32 {
        self.team.get(&who).map_or(0, |radio| radio.opener.missing())
    }

    /// What to keep in flash for a radio of the team, after each report: the battery may go. It is also what a thief finds.
    pub fn saved(&self, who: u8) -> Option<&Saved> {
        self.team.get(&who).map(|radio| radio.opener.saved())
    }
}
