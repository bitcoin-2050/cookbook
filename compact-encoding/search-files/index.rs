//! An index of the texts of a folder: which files hold which words, found without opening the files.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;

use bitcoin2050_compact_encoding::{StreamCursor, open_container, write_container, write_leb128};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::given_files::{files_in, open_file};
use crate::letters::for_each_letter;
use crate::new_file::{NewFile, named};

const FORMAT_VERSION: u8 = 3;
/// Longer than any word and any key: a picture written as text. Its start is kept, and found.
const MAX_WORD_LETTERS: usize = 200;
/// Once open. One that says more is damaged, and none is written that would.
const MAX_INDEX_BYTES: u64 = 1 << 30;

#[derive(Default)]
pub struct Words {
    pub files: Vec<String>,
    /// For each word, the numbers of the files that hold it, the smallest first.
    pub places: BTreeMap<String, Vec<u64>>,
    /// Pictures, for example.
    pub not_text: Vec<String>,
    /// The files and folders that could not be read, and why.
    pub unreadable: Vec<String>,
}

/// Reads every text of the folder and of those inside, a piece at a time. What is no text, or cannot be read, is told, and does not stop the others.
pub fn words_of(folder: &Path) -> Result<Words, Box<dyn Error>> {
    fs::read_dir(folder)?; // the first folder must be there
    let mut words = Words::default();
    for file in files_in(folder) {
        match file {
            Ok(path) => words.add_file(&path),
            Err(reason) => words.unreadable.push(reason),
        }
    }
    Ok(words)
}

impl Words {
    fn add_file(&mut self, path: &Path) {
        let name = path.display().to_string();
        let mut splitter = Splitter::default();
        let mut found = HashSet::new();
        let read = open_file(path).and_then(|file: File| {
            for_each_letter(file, |letter| splitter.push(letter, |word| keep(&mut found, word)))
        });
        match read {
            Ok(()) => {
                splitter.end(|word| keep(&mut found, word));
                self.add_words(name, found);
            }
            Err(error) if error.kind() == ErrorKind::InvalidData => self.not_text.push(name),
            Err(error) => self.unreadable.push(format!("{name}: {error}")),
        }
    }

    pub fn add(&mut self, file: String, text: &str) {
        self.add_words(file, split(text));
    }

    fn add_words(&mut self, file: String, words: impl IntoIterator<Item = String>) {
        let number = self.files.len() as u64;
        self.files.push(file);
        for word in words {
            let places = self.places.entry(word).or_default();
            if places.last() != Some(&number) {
                places.push(number);
            }
        }
    }

    pub fn pack(&self) -> Result<Vec<u8>, String> {
        self.pack_at_most(MAX_INDEX_BYTES)
    }

    /// The numbers of the files go up: each is written as what it adds to the one before, on one byte most of the time.
    pub fn pack_at_most(&self, most_bytes: u64) -> Result<Vec<u8>, String> {
        let (mut files, mut texts) = (Vec::new(), Vec::new());
        let (mut counts, mut places) = (Vec::new(), Vec::new());
        for file in &self.files {
            write_text(&mut files, file);
        }
        for (word, numbers) in &self.places {
            write_text(&mut texts, word);
            write_leb128(&mut counts, numbers.len() as u64);
            let mut last = 0;
            for number in numbers {
                write_leb128(&mut places, number - last);
                last = *number;
            }
        }
        // Whoever finds nothing must know what was not read.
        let mut passed_over = Vec::new();
        for file in self.unreadable.iter().chain(&self.not_text) {
            write_text(&mut passed_over, file);
        }
        let parts = [&files, &texts, &counts, &places, &passed_over];
        let index = write_container(FORMAT_VERSION, &parts.map(Vec::as_slice));
        let bytes = index.len() as u64;
        if bytes > most_bytes {
            return Err(format!(
                "their index would take {bytes} bytes, {most_bytes} at most: make one for each folder"
            ));
        }
        Ok(compress(&index, &EncoderOptions::new(CompressionLevel::DEFAULT)))
    }
}

/// `Don't PANIC` holds `don`, `t` and `panic`. `café` is `cafe`, with or without its accent. Chinese and Japanese put no space between their
/// words: each of their signs is one.
pub fn split(text: &str) -> Vec<String> {
    let (mut words, mut splitter) = (Vec::new(), Splitter::default());
    text.chars().for_each(|letter| splitter.push(letter, |word| words.push(word.to_owned())));
    splitter.end(|word| words.push(word.to_owned()));
    words
}

/// The word that the last letters make. It never holds more than the start of one, however long it is.
#[derive(Default)]
struct Splitter {
    word: String,
    letter_count: usize,
}

impl Splitter {
    /// Calls `found` with each word that this letter ends.
    fn push(&mut self, letter: char, mut found: impl FnMut(&str)) {
        if is_accent_alone(letter) {
            return;
        }
        let is_sign = is_a_word_alone(letter);
        if is_sign || !letter.is_alphanumeric() {
            self.end(&mut found);
        }
        if is_sign {
            found(letter.encode_utf8(&mut [0; 4]));
        } else if letter.is_alphanumeric() && self.letter_count < MAX_WORD_LETTERS {
            for small in letter.to_lowercase().filter(|letter| !is_accent_alone(*letter)) {
                add_plain(small, &mut self.word);
                self.letter_count += 1;
            }
        }
    }

    fn end(&mut self, mut found: impl FnMut(&str)) {
        if self.letter_count > 0 {
            let end = self.word.char_indices().nth(MAX_WORD_LETTERS);
            found(&self.word[..end.map_or(self.word.len(), |(place, _)| place)]);
        }
        self.word.clear();
        self.letter_count = 0;
    }
}

/// A word said a thousand times takes memory once.
fn keep(words: &mut HashSet<String>, word: &str) {
    if !words.contains(word) {
        words.insert(word.to_owned());
    }
}

/// `é` may be written as `e` and an accent that follows it: macOS names its files so.
fn is_accent_alone(letter: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&letter)
}

/// The signs of Chinese, and the two alphabets of Japanese.
fn is_a_word_alone(letter: char) -> bool {
    matches!(letter, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// People search without accents, and write `strasse` for `Straße`. These are the letters of western and central Europe; add those of your
/// languages.
fn add_plain(letter: char, word: &mut String) {
    let plain = match letter {
        'æ' => return word.push_str("ae"),
        'ĳ' => return word.push_str("ij"),
        'ŋ' => return word.push_str("ng"),
        'œ' => return word.push_str("oe"),
        'ß' => return word.push_str("ss"),
        'þ' => return word.push_str("th"),
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' | 'ĸ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŉ' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ŧ' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    };
    word.push(plain);
}

/// The files that hold all the words, or the words that no file holds.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Files(Vec<String>),
    Nowhere(Vec<String>),
}

/// An index as it was packed, open.
pub struct Index(Vec<u8>);

impl Index {
    pub fn open(packed: &[u8]) -> Result<Self, Box<dyn Error>> {
        let index = decompress(packed, &DecoderLimits::for_output(MAX_INDEX_BYTES), None)?;
        if index.first().is_some_and(|version| (1..FORMAT_VERSION).contains(version)) {
            return Err(
                "an older version of this program made it: remove it, and make it again".into()
            );
        }
        let index = Self(index);
        index.parts()?;
        Ok(index)
    }

    /// The files, the words, how many files each has, their numbers, and what was passed over.
    fn parts(&self) -> Result<[&[u8]; 5], Box<dyn Error>> {
        Ok(open_container(&self.0, FORMAT_VERSION)?)
    }

    /// The files that were not read when the index was made. Your word may be in one of them.
    pub fn passed_over(&self) -> Result<Vec<String>, Box<dyn Error>> {
        let [.., passed_over] = self.parts()?;
        names_of(passed_over, |_| true)
    }

    pub fn find(&self, wanted: &[&str]) -> Result<Found, Box<dyn Error>> {
        let [files, texts, counts, places, _] = self.parts()?;
        let mut texts = StreamCursor::new("words", texts);
        let mut counts = StreamCursor::new("counts", counts);
        let mut places = StreamCursor::new("places", places);

        let mut missing: Vec<String> = wanted.iter().flat_map(|words| split(words)).collect();
        if missing.is_empty() {
            return Err("give a word, with letters or digits".into());
        }
        missing.sort();
        missing.dedup();
        let mut found: Option<Vec<u64>> = None;
        while !missing.is_empty() && texts.unread_byte_count() > 0 {
            let word = read_text(&mut texts)?;
            let count = counts.read_leb128_usize()?;
            let Ok(place) = missing.binary_search_by(|each| each.as_str().cmp(word)) else {
                places.skip_leb128(count)?;
                continue;
            };
            missing.remove(place);
            let numbers = read_places(&mut places, count)?;
            found = Some(match found {
                None => numbers,
                Some(before) => shared(&before, &numbers),
            });
        }
        if !missing.is_empty() {
            return Ok(Found::Nowhere(missing));
        }
        let found = found.unwrap_or_default();
        Ok(Found::Files(names_of(files, |number| found.binary_search(&number).is_ok())?))
    }
}

pub fn find(packed: &[u8], wanted: &[&str]) -> Result<Found, Box<dyn Error>> {
    Index::open(packed)?.find(wanted)
}

fn read_places(
    places: &mut StreamCursor<'_, &'static str>,
    count: usize,
) -> Result<Vec<u64>, Box<dyn Error>> {
    let mut numbers = Vec::new();
    let mut last = 0_u64;
    for _ in 0..count {
        last = last.checked_add(places.read_leb128()?).ok_or("a number too large")?;
        numbers.push(last);
    }
    Ok(numbers)
}

fn shared(one: &[u64], other: &[u64]) -> Vec<u64> {
    one.iter().copied().filter(|number| other.binary_search(number).is_ok()).collect()
}

/// Those whose number is wanted, by order of their names.
fn names_of(files: &[u8], is_wanted: impl Fn(u64) -> bool) -> Result<Vec<String>, Box<dyn Error>> {
    let mut files = StreamCursor::new("files", files);
    let mut names = Vec::new();
    let mut number = 0;
    while files.unread_byte_count() > 0 {
        let name = read_text(&mut files)?;
        if is_wanted(number) {
            names.push(name.to_owned());
        }
        number += 1;
    }
    names.sort();
    Ok(names)
}

fn write_text(stream: &mut Vec<u8>, text: &str) {
    write_leb128(stream, text.len() as u64);
    stream.extend_from_slice(text.as_bytes());
}

fn read_text<'index>(
    stream: &mut StreamCursor<'index, &'static str>,
) -> Result<&'index str, Box<dyn Error>> {
    let length = stream.read_leb128_usize()?;
    Ok(str::from_utf8(stream.read_bytes(length)?)?)
}

/// Replaces an older index, and nothing else. Those who search meanwhile have the old one, whole.
pub fn save(path: &Path, packed: &[u8]) -> Result<(), Box<dyn Error>> {
    let mut file = match fs::read(path) {
        Ok(before) if Index::open(&before).is_err() => {
            let reason = "this file is not an index: it stays as it is";
            return Err(format!("{}: {reason}", path.display()).into());
        }
        Ok(_) => NewFile::again(path, &fs::metadata(path)?)?,
        Err(error) if error.kind() == ErrorKind::NotFound => NewFile::create(path)?,
        Err(error) => return Err(named(path, &error).into()),
    };
    file.write_all(packed)?;
    Ok(file.replace()?)
}
