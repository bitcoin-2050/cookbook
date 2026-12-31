use std::io::{self, ErrorKind, Read};
use std::path::{MAIN_SEPARATOR, PathBuf};

use bitcoin2050_zstd::{CompressionLevel, EncoderOptions, compress};

use super::index::{Words, find, split};
use super::letters::for_each_letter;
use super::test_folder::TestFolder;
use super::*;

/// Three texts and a photo.
struct Notes(TestFolder);

impl Notes {
    fn new(test: &str) -> Self {
        let folder = TestFolder::new(test);
        fs::create_dir_all(folder.0.join("notes/2026")).unwrap();
        for (file, text) in [
            ("soup.txt", "Onion soup: one onion, butter, stock."),
            ("bread.txt", "Bread needs flour, water, salt, and time. No butter."),
            ("2026/été.txt", "L'ÉTÉ dure trop peu; du beurre, BUTTER."),
        ] {
            fs::write(folder.0.join("notes").join(file), text).unwrap();
        }
        fs::write(folder.0.join("notes/photo.jpg"), b"butter\xff\xd8").unwrap();
        Self(folder)
    }

    fn folder(&self) -> PathBuf {
        self.0.0.join("notes")
    }

    fn pack(&self) -> Vec<u8> {
        words_of(&self.folder()).unwrap().pack().unwrap()
    }

    /// The names found, without the folder.
    fn found(&self, words: &[&str]) -> Vec<String> {
        let Found::Files(files) = find(&self.pack(), words).unwrap() else {
            panic!("{words:?}: nowhere")
        };
        let start = self.folder().display().to_string().len() + 1;
        files.iter().map(|file| file[start..].replace(MAIN_SEPARATOR, "/")).collect()
    }
}

fn nowhere(words: &[&str]) -> Found {
    Found::Nowhere(words.iter().map(|word| (*word).to_owned()).collect())
}

#[test]
fn passing_the_files_that_hold_every_word_are_found() {
    let notes = Notes::new("passing");
    assert_eq!(notes.found(&["butter"]), ["2026/été.txt", "bread.txt", "soup.txt"]);
    assert_eq!(notes.found(&["butter", "onion"]), ["soup.txt"]);
    assert_eq!(notes.found(&["butter", "onion", "flour"]), [""; 0]);
}

#[test]
fn breaking_another_file_is_neither_read_nor_replaced() {
    let notes = Notes::new("breaking");
    let photo = notes.folder().join("photo.jpg");
    let error = save(&photo, b"").unwrap_err().to_string();
    let expected = format!("{}: this file is not an index: it stays as it is", photo.display());
    assert_eq!(error, expected);
    assert_eq!(fs::read(&photo).unwrap(), b"butter\xff\xd8");

    let mut damaged = notes.pack();
    let last = damaged.len() - 1;
    damaged[last] ^= 1;
    let error = find(&damaged, &["butter"]).unwrap_err().to_string();
    assert!(error.starts_with("content checksum "), "{error}");
}

/// A word cut short, one that is nowhere, and one longer than any word: each is named, and none is left out.
#[test]
fn breaking_a_word_that_is_nowhere_is_named() {
    let notes = Notes::new("nowhere");
    let packed = notes.pack();
    let long = "q".repeat(270);
    assert_eq!(find(&packed, &["butter", "butte"]).unwrap(), nowhere(&["butte"]));
    let asked = find(&packed, &["butter", &long, "coffee"]).unwrap();
    assert_eq!(asked, nowhere(&["coffee", &long[..200]]));
    let error = find(&packed, &["!?"]).unwrap_err().to_string();
    assert_eq!(error, "give a word, with letters or digits");
}

/// The keys of two customers, or two addresses of Bitcoin: they were taken for one word when they began alike.
#[test]
fn breaking_two_long_keys_that_begin_alike_are_two_words() {
    let keys = ["a", "b"].map(|end| "0f".repeat(64) + end);
    let mut words = Words::default();
    words.add("alice.txt".to_owned(), &keys[0]);
    words.add("bob.txt".to_owned(), &keys[1]);
    let found = find(&words.pack().unwrap(), &[&keys[1]]).unwrap();
    assert_eq!(found, Found::Files(vec!["bob.txt".to_owned()]));
}

#[test]
fn breaking_a_file_that_is_not_text_is_told_and_stops_nobody() {
    let notes = Notes::new("photo");
    let words = words_of(&notes.folder()).unwrap();
    assert_eq!(words.files.len(), 3);
    let photo = notes.folder().join("photo.jpg").display().to_string();
    assert_eq!((words.not_text, words.unreadable), (vec![photo], Vec::new()));
}

/// Its words were in no answer, and nobody was told.
#[cfg(unix)]
#[test]
fn breaking_a_link_is_told_too() {
    let notes = Notes::new("link");
    let (link, back) = (notes.folder().join("again.txt"), notes.folder().join("2026/back"));
    std::os::unix::fs::symlink(notes.folder().join("soup.txt"), &link).unwrap();
    std::os::unix::fs::symlink(notes.folder(), &back).unwrap();
    let words = words_of(&notes.folder()).unwrap();
    assert_eq!(words.files.len(), 3);
    let mut told = words.unreadable;
    told.sort();
    let words = "a link is not followed: give what it leads to";
    let expected = [back, link].map(|path| format!("{}: {words}", path.display()));
    assert_eq!(told, expected);
}

#[test]
fn neutral_capitals_and_signs_do_not_count() {
    let notes = Notes::new("neutral");
    for asked in [&["Butter!", "ONION"][..], &["onion butter"], &["onion", "onion", "butter"]] {
        assert_eq!(notes.found(asked), ["soup.txt"], "{asked:?}");
    }
    // With its accents, without them, or with accents written apart.
    for asked in ["été", "ete", "e\u{301}te\u{301}"] {
        assert_eq!(notes.found(&[asked]), ["2026/été.txt"], "{asked}");
    }
    // A word said twice in a file is written once: the index stays small.
    let words = words_of(&notes.folder()).unwrap();
    assert!(words.places.values().all(|places| places.is_sorted_by(|one, next| one < next)));
}

/// `cafe` found `café`, and `strasse` did not find `Straße`.
#[test]
fn neutral_the_letters_of_europe_are_found_without_their_signs() {
    for (written, typed) in [
        ("Straße GROẞE", "strasse grosse"),
        ("Œuvre, sœur", "oeuvre soeur"),
        ("Ærø smørrebrød", "aero smorrebrod"),
        ("Łódź, Ħamrun", "lodz hamrun"),
        ("Þingvellir Ísafjörður", "thingvellir isafjordur"),
        ("İstanbul ŷ ŵ ŭ ĵ", "istanbul y w u j"),
    ] {
        assert_eq!(split(written), split(typed), "{written}");
    }
    // Every letter of the two tables of western and central Europe has a plain form.
    let letters = ('à'..='ž').filter(|letter| letter.is_lowercase() && *letter != '÷');
    let left: String = letters.filter(|letter| !split(&letter.to_string())[0].is_ascii()).collect();
    assert_eq!(left, "");
}

#[test]
fn inverse_a_new_index_takes_the_place_of_the_old_one() {
    let notes = Notes::new("inverse");
    let index = notes.0.0.join("notes.index");
    save(&index, &notes.pack()).unwrap();
    fs::remove_file(notes.folder().join("soup.txt")).unwrap();
    save(&index, &notes.pack()).unwrap();
    assert_eq!(find(&fs::read(&index).unwrap(), &["onion"]).unwrap(), nowhere(&["onion"]));
    assert_eq!(fs::read_dir(&notes.0.0).unwrap().count(), 2, "the notes and their index");
}

/// They put no space between their words: a file is found by a part of a sentence.
#[test]
fn derived_japanese_is_found_sign_by_sign() {
    let mut words = Words::default();
    words.add("tea".to_owned(), "熱いお茶をください。");
    words.add("rice".to_owned(), "ご飯をください。");
    let files = find(&words.pack().unwrap(), &["お茶"]).unwrap();
    assert_eq!(files, Found::Files(vec!["tea".to_owned()]));
}

/// Every word of three hundred files, looked for one by one, against a search that opens them all.
#[test]
fn derived_the_index_finds_what_reading_every_file_finds() {
    let mut words = Words::default();
    let texts: Vec<String> = (1_u32..=300)
        .map(|file| {
            let held = (2..60).filter(|number| file % number == 0);
            held.map(|number| format!("w{number} ")).collect()
        })
        .collect();
    for (number, text) in texts.iter().enumerate() {
        words.add(format!("{number:03}"), text);
    }
    let packed = words.pack().unwrap();
    for number in 2..61 {
        let word = format!("w{number}");
        let reading = texts.iter().enumerate().filter(|(_, text)| split(text).contains(&word));
        let expected: Vec<String> = reading.map(|(file, _)| format!("{file:03}")).collect();
        let found = find(&packed, &[&word]).unwrap();
        let expected = if number == 60 { nowhere(&[&word]) } else { Found::Files(expected) };
        assert_eq!(found, expected, "{word}");
    }
}

fn in_utf16(text: &str, bytes_of: fn(u16) -> [u8; 2]) -> Vec<u8> {
    "\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(bytes_of).collect()
}

/// What Windows calls "Unicode". The word was there, and `find` said that no file had it.
#[test]
fn passing_a_text_in_utf16_is_read_too() {
    let notes = Notes::new("utf16");
    for (name, bytes_of) in
        [("small.txt", u16::to_le_bytes as fn(u16) -> [u8; 2]), ("large.txt", u16::to_be_bytes)]
    {
        fs::write(notes.folder().join(name), in_utf16("witness Morel, 🎻 été", bytes_of)).unwrap();
    }
    assert_eq!(notes.found(&["morel", "ete"]), ["large.txt", "small.txt"]);
}

/// Your word may be in a file that was passed over: whoever finds nothing is told, and `passed-over` names it.
#[test]
fn breaking_what_was_not_read_is_told_with_each_answer() {
    let notes = Notes::new("not-read");
    fs::write(notes.folder().join("old.txt"), b"witness Ren\xe9").unwrap();
    let index = Index::open(&notes.pack()).unwrap();
    assert_eq!(index.find(&["witness"]).unwrap(), nowhere(&["witness"]));
    let expected =
        ["old.txt", "photo.jpg"].map(|name| notes.folder().join(name).display().to_string());
    assert_eq!(index.passed_over().unwrap(), expected);
    let refusal = find_in(&index, "words.index", &["witness"]).unwrap_err().to_string();
    assert_eq!(refusal, "no file that was read has: witness");
}

/// Gives a few bytes at a time, as a slow disk does.
struct Slow<'bytes>(&'bytes [u8]);

impl Read for Slow<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = buffer.len().min(4_999);
        self.0.read(&mut buffer[..count])
    }
}

/// A file is read by pieces, and a letter may be cut between two of them.
#[test]
fn neutral_the_pieces_in_which_a_text_comes_do_not_matter() {
    let words: String = (0..20_000).map(|number| format!("é熱🎻 {number} ")).collect();
    for shift in 0..12 {
        let text = "a".repeat(shift) + &words;
        let texts = [
            text.clone().into_bytes(),
            in_utf16(&text, u16::to_le_bytes),
            in_utf16(&text, u16::to_be_bytes),
        ];
        for bytes in texts {
            let mut letters = String::new();
            for_each_letter(Slow(&bytes), |letter| letters.push(letter)).unwrap();
            assert!(letters == text, "{shift}");
        }
    }
}

/// The image of a disk is larger than the memory, and most of it is zeros: its first bytes are enough. It was read whole, and counted as a text.
#[test]
fn breaking_a_file_of_zeros_is_no_text_and_is_not_read_to_its_end() {
    let kind_of = |source: &mut dyn Read| for_each_letter(source, |_| ()).unwrap_err().kind();
    assert_eq!(kind_of(&mut io::repeat(0)), ErrorKind::InvalidData);
    for no_text in [&b"\xff\xfea"[..], b"\xff\xfe\x00\xd8", b"\xff\xfe\0\0", b"caf\xc3", b"a\0b\0"]
    {
        assert_eq!(kind_of(&mut &no_text[..]), ErrorKind::InvalidData, "{no_text:?}");
    }
    let letters = std::cell::Cell::new(0);
    for_each_letter(&b""[..], |_| letters.set(1)).unwrap();
    assert_eq!(letters.get(), 0);
}

#[test]
fn breaking_the_index_of_an_older_version_says_what_to_do() {
    let options = EncoderOptions::new(CompressionLevel::DEFAULT);
    let older = compress(&[2, 0, 0, 0, 0], &options);
    let refusal = Index::open(&older).err().unwrap().to_string();
    let expected = "an older version of this program made it: remove it, and make it again";
    assert_eq!(refusal, expected);
}

/// An index of more than a gigabyte was written without a word, and then nobody could search in it, nor make it again.
#[test]
fn breaking_an_index_too_large_to_be_read_is_refused_before_it_is_written() {
    let mut words = Words::default();
    words.add("notes.txt".to_owned(), "onion soup");
    assert!(words.pack_at_most(100).is_ok());
    let refusal = words.pack_at_most(30).unwrap_err();
    let expected = "their index would take 31 bytes, 30 at most: make one for each folder";
    assert_eq!(refusal, expected);
}
