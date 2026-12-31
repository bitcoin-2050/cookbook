//! A post: a computer in another town that keeps sealed pieces. It cannot open them, and it says what it has when the headquarters calls.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::card::check_name;
use crate::files::{Readers, named, read_small, replace};

/// Both ends say it: another program with the same keys is not this one.
pub const PURPOSE: &str = "posts of my-organisation v1";
/// A piece and its seal, or a card.
const MOST_FILE_BYTES: usize = 32 << 20;
const PIECE_OF_A_CARD_BYTES: usize = 512 << 10;

pub struct Post {
    folder: PathBuf,
    /// Each call has a thread, and two of them may bring the same piece at the same moment.
    one_at_a_time: Mutex<()>,
}

/// `north-plan 3`, or `north-plan 3 17` for its piece 17.
struct Label {
    name: String,
    version: u32,
    piece: Option<u32>,
}

impl Label {
    fn read(text: &[u8]) -> Result<Self, String> {
        let words: Vec<&str> = str::from_utf8(text).unwrap_or_default().split(' ').collect();
        let number = |word: &str| word.parse().map_err(|_| "a number is damaged".to_owned());
        let (name, version, piece) = match words[..] {
            [name, version] => (name, number(version)?, None),
            [name, version, piece] => (name, number(version)?, Some(number(piece)?)),
            _ => return Err("this is no name of a dossier".to_owned()),
        };
        check_name(name)?;
        Ok(Self { name: name.to_owned(), version, piece })
    }
}

impl Post {
    pub fn open(folder: &Path) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        Ok(Self { folder: folder.to_owned(), one_at_a_time: Mutex::new(()) })
    }

    fn folder_of(&self, label: &Label) -> PathBuf {
        self.folder.join(format!("{}.{}", label.name, label.version))
    }

    fn file(&self, label: &Label) -> PathBuf {
        let name = label.piece.map_or("card".to_owned(), |piece| format!("{piece:06}.piece"));
        self.folder_of(label).join(name)
    }

    /// Does what the headquarters asks until it hangs up. Nobody else gets as far as here.
    pub fn answer(&self, headquarters: &mut KnownPeer) -> Result<(), CallError> {
        loop {
            let (word, bytes) = match headquarters.hear_any() {
                Err(CallError::HungUp) => return Ok(()),
                heard => heard?,
            };
            if let Err(why) = self.do_one(headquarters, &word, &bytes)? {
                headquarters.decline(&why)?;
            }
        }
    }

    /// The outer error ends the call; the inner one is told to the headquarters, and the call goes on.
    fn do_one(
        &self,
        headquarters: &mut KnownPeer,
        word: &str,
        bytes: &[u8],
    ) -> Result<Result<(), String>, CallError> {
        let label = match Label::read(bytes) {
            Ok(label) => label,
            Err(why) if word != "names" => return Ok(Err(why)),
            Err(_) => Label { name: String::new(), version: 0, piece: None },
        };
        let answer = match word {
            "keep" => {
                let mut content = headquarters.hear("content")?;
                while content.len() < MOST_FILE_BYTES {
                    match headquarters.hear_any()? {
                        (more, part) if more == "content" => content.extend(part),
                        _ => break,
                    }
                }
                self.keep(&label, &content).map(|()| ("kept", Vec::new()))
            }
            "give" => self.give(&label).map(|content| ("content", content)),
            "have" => self.what_it_has(&label).map(|lines| ("has", lines.into_bytes())),
            "names" => self.names().map(|names| ("names", names.into_bytes())),
            _ => Err("a post does not do this".to_owned()),
        };
        let (word, content) = match answer {
            Ok(answer) => answer,
            Err(why) => return Ok(Err(why)),
        };
        for part in content.chunks(PIECE_OF_A_CARD_BYTES) {
            headquarters.say(word, part)?;
        }
        headquarters.say("end", b"")?;
        Ok(Ok(()))
    }

    /// On the disk before the headquarters is told.
    fn keep(&self, label: &Label, content: &[u8]) -> Result<(), String> {
        let folder = self.folder_of(label);
        fs::create_dir_all(&folder).map_err(|error| named(&folder, &error))?;
        let path = self.file(label);
        let _held = self.one_at_a_time.lock().unwrap_or_else(PoisonError::into_inner);
        replace(&path, Readers::OwnerOnly, content).map_err(|error| named(&path, &error))
    }

    fn give(&self, label: &Label) -> Result<Vec<u8>, String> {
        let path = self.file(label);
        match fs::exists(&path) {
            Ok(true) => read_small(&path, MOST_FILE_BYTES),
            _ => Err("it is not here".to_owned()),
        }
    }

    /// `17 <sha256>` for each piece, read from the disk now: a bit that the disk has lost shows.
    fn what_it_has(&self, label: &Label) -> Result<String, String> {
        let folder = self.folder_of(label);
        let entries = match fs::read_dir(&folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(String::new()),
            entries => entries.map_err(|error| named(&folder, &error))?,
        };
        let mut lines = String::new();
        for entry in entries {
            let path = entry.map_err(|error| named(&folder, &error))?.path();
            if path.extension().is_none_or(|ending| ending != "piece") {
                continue;
            }
            let number = path.file_stem().and_then(|name| name.to_str()?.parse::<u32>().ok());
            let Some(number) = number else { continue };
            let sha256 = Sha256::digest(&read_small(&path, MOST_FILE_BYTES)?);
            lines = format!("{lines}{number} {}\n", hex::encode(&sha256));
        }
        Ok(lines)
    }

    /// `north-plan 3` for each dossier whose card is here.
    fn names(&self) -> Result<String, String> {
        let mut names = String::new();
        for entry in fs::read_dir(&self.folder).map_err(|error| named(&self.folder, &error))? {
            let entry = entry.map_err(|error| named(&self.folder, &error))?;
            let folder = entry.file_name().to_string_lossy().into_owned();
            let is_carded = fs::exists(entry.path().join("card")).unwrap_or(false);
            if let Some((name, version)) = folder.rsplit_once('.').filter(|_| is_carded) {
                names = format!("{names}{name} {version}\n");
            }
        }
        Ok(names)
    }
}

/// Asks a post for one thing, and gives what it answers.
pub fn ask(post: &mut KnownPeer, word: &str, label: &str) -> Result<Vec<u8>, CallError> {
    post.say(word, label.as_bytes())?;
    all_of(post)
}

pub fn keep(post: &mut KnownPeer, label: &str, content: &[u8]) -> Result<(), CallError> {
    post.say("keep", label.as_bytes())?;
    for part in content.chunks(PIECE_OF_A_CARD_BYTES) {
        post.say("content", part)?;
    }
    post.say("end", b"")?;
    all_of(post).map(drop)
}

fn all_of(post: &mut KnownPeer) -> Result<Vec<u8>, CallError> {
    let mut content = Vec::new();
    loop {
        let (word, part) = post.hear_any()?;
        if word == "end" || content.len() > MOST_FILE_BYTES {
            return Ok(content);
        }
        content.extend(part);
    }
}
