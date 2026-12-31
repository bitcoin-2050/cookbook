//! Winners drawn from a block that nobody has seen yet, so that everybody can draw them again.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;

use bitcoin2050_primitives::{BlockHash, Hash256, Sha256, hex};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::counted::counted;

/// The letters of Cyrillic and Greek that look like one of ours, small or capital, after it.
const LOOK_ALIKES: [(char, &str); 23] = [
    ('a', "аα"),
    ('b', "вьβ"),
    ('c', "с"),
    ('d', "ԁ"),
    ('e', "еε"),
    ('g', "ԍ"),
    ('h', "нһη"),
    ('i', "іι"),
    ('j', "ј"),
    ('k', "кκ"),
    ('l', "ӏ"),
    ('m', "мμ"),
    ('n', "пν"),
    ('o', "оο"),
    ('p', "рρ"),
    ('q', "ԛ"),
    ('r', "г"),
    ('s', "ѕ"),
    ('t', "тτ"),
    ('w', "ԝ"),
    ('x', "хχ"),
    ('y', "уүυ"),
    ('z', "ζ"),
];

/// Those of the old files of records. Python takes them for spaces, and Unicode does not: around a name, one list would have two fingerprints.
const OLD_SEPARATORS: RangeInclusive<char> = '\u{1c}'..='\u{1f}';

/// Who takes part, one name a line, in the order that you published.
#[derive(Debug, PartialEq, Eq)]
pub struct Entrants {
    pub names: Vec<String>,
    /// That of the names, one a line.
    pub fingerprint: String,
}

/// All that decides who wins, but for the block: publish it before this block comes. Whoever changes a name, the block or the number of winners after that
/// has another fingerprint.
#[derive(Debug, PartialEq, Eq)]
pub struct Announcement {
    height: usize,
    winners: usize,
    entrants: usize,
    list: String,
}

impl Announcement {
    pub fn new(entrants: &Entrants, height: usize, winners: usize) -> Result<Self, String> {
        let count = entrants.names.len();
        refuse_a_bad_number(winners, count)?;
        Ok(Self { height, winners, entrants: count, list: entrants.fingerprint.clone() })
    }

    /// The SHA-256 of its words.
    pub fn fingerprint(&self) -> String {
        hex::encode(&Sha256::digest(self.to_string().as_bytes()))
    }

    /// `announced` is the fingerprint that everybody saw.
    pub fn check(&self, announced: &str) -> Result<(), String> {
        let now = self.fingerprint();
        if now == announced {
            return Ok(());
        }
        Err(format!(
            "this is not what was announced. Now it is `{self}`, whose fingerprint is {now}"
        ))
    }
}

impl fmt::Display for Announcement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { height, winners, entrants, list } = self;
        write!(formatter, "block {height}, winners {winners}, entrants {entrants}, list {list}")
    }
}

fn refuse_a_bad_number(winners: usize, count: usize) -> Result<(), String> {
    if winners == 0 || winners > count {
        let (entrants, winners) = (counted(count, "entrant"), counted(winners, "winner"));
        return Err(format!("{entrants} cannot give {winners}"));
    }
    Ok(())
}

impl Entrants {
    pub fn read(list: &str) -> Result<Self, String> {
        // The names alone count: not how your editor ends its lines, nor the mark that some put before the first one.
        let list = list.strip_prefix('\u{feff}').unwrap_or(list);
        let lines = list.split(['\n', '\r']).map(str::trim);
        let names: Vec<String> = lines.filter(|name| !name.is_empty()).map(str::to_owned).collect();
        if names.is_empty() {
            return Err("nobody is on this list".to_owned());
        }
        let mut seen = BTreeMap::new();
        for (place, name) in (1..).zip(&names) {
            if let Some(unseen) = name.chars().find(|letter| OLD_SEPARATORS.contains(letter)) {
                return Err(format!(
                    "the name number {place} has a character that nobody sees, U+{:04X}: type it again",
                    u32::from(unseen)
                ));
            }
            let read = as_people_read(name);
            if read.is_empty() {
                return Err(format!("nobody can read the name number {place}: it has no letter"));
            }
            if let Some([one, other]) = two_alphabets_in_a_word(&read) {
                return Err(format!(
                    "{name}, number {place}, has {one} and {other} letters in one word: type it again in one alphabet"
                ));
            }
            if let Some((first_place, first)) = seen.insert(look_of(&read), (place, name)) {
                return Err(format!(
                    "somebody is on the list twice, or two people whom nobody can tell apart: {first}, number {first_place}, and {name}, number {place}"
                ));
            }
        }
        let fingerprint = hex::encode(&Sha256::digest(names.join("\n").as_bytes()));
        Ok(Self { names, fingerprint })
    }
}

/// The same for all the ways to write a name. A keyboard writes `é` as one letter, and another one as `e` and its accent; some people write
/// their name in capitals, or in the bold letters of a social network; and a table copied from a page brings spaces that nobody sees.
fn as_people_read(name: &str) -> String {
    // Plain letters first: a bold one has no small letter. Then capitals, where `ß` is `SS`.
    let plain: String = name.chars().filter(|letter| is_seen(*letter)).nfkd().collect();
    let small: String = plain.to_uppercase().to_lowercase().nfkd().collect();
    small.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Unicode has letters that show nothing: they join two others, or turn the way of the text. It calls them ignorable.
fn is_seen(letter: char) -> bool {
    let is_ignorable = matches!(
        u32::from(letter),
        0xad | 0x34f | 0x61c | 0x115f..=0x1160 | 0x17b4..=0x17b5 | 0x180b..=0x180f
            | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f | 0x2800 | 0x3164
            | 0xfe00..=0xfe0f | 0xfeff | 0xffa0 | 0xfff0..=0xfffb | 0x1bca0..=0x1bca3
            | 0x1d173..=0x1d17a | 0xe0000..=0xe0fff
    );
    !is_ignorable && (letter.is_whitespace() || !letter.is_control())
}

/// `Аna` with the first letter of a Russian keyboard is not `Ana`, and nobody sees it. No language has both alphabets in one word.
fn two_alphabets_in_a_word(name: &str) -> Option<[&'static str; 2]> {
    let ends_a_word = |letter: char| !letter.is_alphabetic() && !is_combining_mark(letter);
    name.split(ends_a_word).find_map(|word| {
        let mut alphabets = word.chars().filter_map(alphabet_of);
        let one = alphabets.next()?;
        alphabets.find(|other| *other != one).map(|other| [one, other])
    })
}

/// The alphabets that have letters alike. In the others, Arabic or Chinese for example, nobody takes a letter for one of ours.
fn alphabet_of(letter: char) -> Option<&'static str> {
    match u32::from(letter) {
        0x61..=0x7a | 0xdf..=0x2af | 0x1d00..=0x1dbf => Some("Latin"),
        0x370..=0x3ff => Some("Greek"),
        0x400..=0x52f => Some("Cyrillic"),
        0x530..=0x58f => Some("Armenian"),
        0x13a0..=0x13ff | 0xab70..=0xabbf => Some("Cherokee"),
        _ => None,
    }
}

/// `Сосо`, all in Russian letters, is a name of its own. Beside `Coco`, nobody would know which of the two has won.
fn look_of(name: &str) -> String {
    let ours = |letter: char| LOOK_ALIKES.iter().find(|(_, theirs)| theirs.contains(letter));
    name.chars().map(|letter| ours(letter).map_or(letter, |(ours, _)| *ours)).collect()
}

/// A fingerprint as somebody types it again, from a poster for example.
pub fn fingerprint_in(text: &str) -> Result<String, String> {
    match hex::decode(&text.to_lowercase()) {
        Ok(bytes) if bytes.len() == 32 => Ok(hex::encode(&bytes)),
        _ => Err(format!("`{text}` is not a fingerprint: it has 64 letters and digits")),
    }
}

/// Each line of the list is hashed with the block: the lowest hashes win, in their order.
pub fn draw<'list>(
    block: &BlockHash,
    entrants: &'list Entrants,
    winners: usize,
) -> Result<Vec<&'list str>, String> {
    refuse_a_bad_number(winners, entrants.names.len())?;
    let mut tickets: Vec<(Hash256, &str)> = (1..)
        .zip(&entrants.names)
        .map(|(line, name)| (ticket_of(block, line), name.as_str()))
        .collect();
    tickets.sort_by_key(|(hash, _)| *hash.as_bytes());
    Ok(tickets.into_iter().take(winners).map(|(_, name)| name).collect())
}

/// SHA-256, twice, of the hash of the block, a space, and the number of the line, all as text.
fn ticket_of(block: &BlockHash, line: usize) -> Hash256 {
    Hash256::double_sha256(format!("{block} {line}").as_bytes())
}
