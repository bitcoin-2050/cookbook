//! Videos that are masked on the disk, played from any moment, by those who have a link.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_obfuscation::{ObfuscatedReader, ObfuscatedWriter, ObfuscationKey};
use bitcoin2050_primitives::{HmacSha256, hex};

use crate::key::{KEY_FILE, key_between, key_of, key_of_new, put_back};
use crate::new_file::{NewFile, is_unfinished, named, refuse_if_others_read, remove_abandoned};

/// What signs the links. Whoever has it makes links: it stays on the server. Remove it, and every link given before is worth nothing.
const SECRET_FILE: &str = "links.secret";
const SECRET_BYTES: usize = 32;

pub struct Videos {
    folder: PathBuf,
    key: ObfuscationKey,
    secret: Vec<u8>,
}

/// Why a video is not given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The link was changed, or somebody made it up.
    NotOurs,
    TooLate,
    /// It was taken away.
    Gone,
    /// It is there, and the system does not open it, for this reason: too many files are open, or it is closed to this program.
    NotNow(String),
}

impl Videos {
    /// Makes the folder and draws its key, the first time. In a folder that has videos, a new key would turn them all into noise: one that is
    /// not there is lost, and has to be found.
    pub fn open(folder: &Path) -> Result<Self, Box<dyn Error>> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        // The copies that a crash cut. One that another program is still making is locked, and stays.
        remove_abandoned(folder)?;
        // The videos before the key: another program may start now, and it writes the key first.
        let key = if has_videos(folder)? { key_of(folder)? } else { key_of_new(folder)? };
        Ok(Self { folder: folder.to_owned(), key, secret: secret_in(folder, key)? })
    }

    /// Copies a video in the folder, masked. One that has the same name stays as it is, and this is an error.
    pub fn add(&self, video: &Path) -> Result<String, Box<dyn Error>> {
        let name = video.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if !is_name(name) {
            let words = if name.contains('.') {
                "a video cannot have this name here: give it another one".to_owned()
            } else {
                format!("give its name an ending, as in {name}.mp4")
            };
            return Err(format!("{}: {words}", video.display()).into());
        }
        let mut source = File::open(video).map_err(|error| named(video, &error))?;
        let mut file = NewFile::create_private(&self.folder.join(name))?;
        io::copy(&mut source, &mut ObfuscatedWriter::new(&mut file, self.key))
            .map_err(|error| named(video, &error))?;
        file.keep()?;
        Ok(name.to_owned())
    }

    /// What follows the address of your site: `/film.mp4?until=1798300000&seal=…`. It plays this video, until then.
    pub fn link(&self, name: &str, until: u64) -> Result<String, Box<dyn Error>> {
        let path = self.folder.join(name);
        if !is_name(name) || !path.is_file() {
            return Err(format!("{}: no such video", path.display()).into());
        }
        let seal = hex::encode(&self.seal_of(name, until).finalize());
        Ok(format!("/{}?until={until}&seal={seal}", in_an_address(name)))
    }

    /// The video of a link, and its size. Nothing on the disk is touched before the seal was found good.
    pub fn of_link(&self, name: &str, query: &str) -> Result<(File, u64), Refusal> {
        let value = |wanted: &str| {
            let words = query.split('&').filter_map(|word| word.split_once('='));
            words.into_iter().find(|(known, _)| *known == wanted).map(|(_, value)| value)
        };
        let until = value("until").and_then(|until| until.parse().ok()).ok_or(Refusal::NotOurs)?;
        let seal = value("seal").and_then(|seal| hex::decode(seal).ok()).ok_or(Refusal::NotOurs)?;
        // `matches` takes the same time wherever the first difference is: nobody finds a seal by trying.
        if !is_name(name) || !self.seal_of(name, until).matches(&seal) {
            return Err(Refusal::NotOurs);
        }
        if seconds_now() > until {
            return Err(Refusal::TooLate);
        }
        let path = self.folder.join(name);
        let not_given = |error: io::Error| match error.kind() {
            io::ErrorKind::NotFound => Refusal::Gone,
            _ => Refusal::NotNow(named(&path, &error).to_string()),
        };
        let video = File::open(&path).map_err(not_given)?;
        let size = video.metadata().map_err(not_given)?.len();
        Ok((video, size))
    }

    /// The video from this place on, in plain. What comes before is not even read.
    pub fn plain_from(&self, video: File, start: u64) -> io::Result<impl Read> {
        let mut plain = ObfuscatedReader::new(video, self.key);
        plain.seek(SeekFrom::Start(start))?;
        Ok(plain)
    }

    fn seal_of(&self, name: &str, until: u64) -> HmacSha256 {
        let mut seal = HmacSha256::new(&self.secret);
        seal.update(format!("video {until} {name}").as_bytes());
        seal
    }
}

pub fn seconds_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Puts back the key of a folder that has lost it. `original` is one of its videos, as it was before.
pub fn find_key(folder: &Path, original: &Path) -> Result<(), Box<dyn Error>> {
    let masked = folder.join(original.file_name().unwrap_or_default());
    let open = |path: &Path| File::open(path).map_err(|error| named(path, &error));
    let key = key_between(open(&masked)?, open(original)?)?;
    let (masked, original) = (masked.display(), original.display());
    put_back(folder, key.ok_or_else(|| format!("{masked} was not made from {original}"))?)
}

/// Masked as the videos: whoever gives a new key to the folder treats all that is in it in the same way.
fn secret_in(folder: &Path, key: ObfuscationKey) -> Result<Vec<u8>, Box<dyn Error>> {
    let path = folder.join(SECRET_FILE);
    if !path.try_exists()? {
        let mut secret = [0; SECRET_BYTES];
        getrandom::fill(&mut secret)?;
        let mut file = NewFile::create_private(&path)?;
        ObfuscatedWriter::new(&mut file, key).write_all(&secret)?;
        match file.keep() {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error.into()),
            _ => {} // another program made one meanwhile: it will do
        }
    }
    let secret = key.applied_to_file(fs::read(&path).map_err(|error| named(&path, &error))?);
    if secret.len() != SECRET_BYTES {
        return Err(format!("{}: this is not a secret of ours", path.display()).into());
    }
    refuse_if_others_read(&path, "secret")?;
    Ok(secret)
}

fn has_videos(folder: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        if entry?.file_name().to_str().is_some_and(is_name) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Neither a path, nor a hidden file, nor what is ours, nor a video that is still being copied. Any letter of any language is good, and an ending is
/// needed: a browser knows a film by it.
fn is_name(name: &str) -> bool {
    let is_ours = name.starts_with(KEY_FILE) || name.starts_with(SECRET_FILE);
    let is_path = name.contains(['/', '\\', ':']) || name.contains(char::is_control);
    !name.starts_with('.')
        && name.contains('.')
        && !is_ours
        && !is_path
        && !is_unfinished(Path::new(name))
}

/// `my film.mp4` is written `my%20film.mp4` in an address.
fn in_an_address(name: &str) -> String {
    let written = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
            char::from(byte).to_string()
        }
        other => format!("%{other:02X}"),
    };
    name.bytes().map(written).collect()
}

/// The part that a browser asks for when somebody jumps to the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub start: u64,
    pub length: u64,
    pub is_whole: bool,
}

/// `bytes=500-999`, `bytes=500-` to the end, `bytes=-500` for the last ones (RFC 9110, section 14). `None` when the video has no such part.
/// What is written another way is answered with the whole, as the specification allows.
pub fn part_of(range: &str, size: u64) -> Option<Part> {
    let whole = Part { start: 0, length: size, is_whole: true };
    let Some((first, last)) = range.strip_prefix("bytes=").and_then(|range| range.split_once('-'))
    else {
        return Some(whole);
    };
    let (start, end) = match (first.parse::<u64>(), last.parse::<u64>()) {
        (Ok(first), Ok(last)) if first <= last => (first, last.saturating_add(1).min(size)),
        (Ok(first), Err(_)) if last.is_empty() => (first, size),
        (Err(_), Ok(count)) if first.is_empty() => (size.saturating_sub(count), size),
        _ => return Some(whole),
    };
    (start < end).then(|| Part { start, length: end - start, is_whole: false })
}
