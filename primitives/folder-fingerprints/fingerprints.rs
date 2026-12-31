//! The fingerprint of every file of a folder, and what changed since the last time.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, FileType};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::{Sha256, hex};
use unicode_normalization::UnicodeNormalization;

use crate::every_processor::on_every_processor;
use crate::files::{Readers, write_new};

/// A film does not fit in memory: it is read by pieces.
const PIECE_BYTES: usize = 1 << 20;
const FINGERPRINT_LETTERS: usize = 64;
/// Before the fingerprint of where a link leads. `sha256sum` takes the line for a remark, and goes on.
const LINK: &str = "# link ";
/// In the place of a fingerprint, for what has no content: these are remarks too.
const EMPTY_FOLDER: &str = "# empty folder";
const PIPE_OR_DEVICE: &str = "# pipe or device";
/// How the name ends that `files.rs` gives to a list until it is whole.
pub const BEING_WRITTEN: &str = ".being-written";

/// The files of a list, by their name in the folder: `2026/sea.jpg`. A name is bytes, since a system may hold one that is no text.
pub type Fingerprints = BTreeMap<Vec<u8>, String>;
/// What was found in a folder. A file or a folder that cannot be read is there too, with the reason: a dying disk has some.
pub type Found = BTreeMap<Vec<u8>, Result<String, String>>;

/// Reads every file of `folder` and of those inside, but for `list`, which may be kept there. A link is not followed, it could go round in
/// circles: where it leads is what counts.
pub fn fingerprints_of(folder: &Path, list: &Path) -> io::Result<Found> {
    let (mut found, mut files) = (Found::new(), Vec::new());
    let mut folders = vec![(folder.to_path_buf(), Vec::new())];
    while let Some((folder, start_of_name)) = folders.pop() {
        let mut entries = match entries_of(&folder) {
            Ok(entries) => entries,
            Err(error) if start_of_name.is_empty() => return Err(named(&folder, &error)),
            Err(error) => {
                found.insert(start_of_name, Err(error.to_string()));
                continue;
            }
        };
        entries.retain(|(path, _)| !is_the_same_file(path, list));
        if entries.is_empty() && !start_of_name.is_empty() {
            found.insert(start_of_name, Ok(EMPTY_FOLDER.to_owned()));
            continue;
        }
        for (path, kind) in entries {
            let last = path.file_name().unwrap_or_default().as_encoded_bytes();
            let name = [start_of_name.as_slice(), last].concat();
            if kind.is_dir() {
                folders.push((path, [name.as_slice(), b"/"].concat()));
            } else if kind.is_symlink() {
                let target = fs::read_link(&path).map_err(|error| error.to_string());
                let fingerprint = target.map(|target| {
                    let target = target.as_os_str().as_encoded_bytes();
                    format!("{LINK}{}", hex::encode(&Sha256::digest(target)))
                });
                found.insert(name, fingerprint);
            } else if kind.is_file() {
                files.push((name, path));
            } else {
                found.insert(name, Ok(PIPE_OR_DEVICE.to_owned()));
            }
        }
    }
    // Nearly all the time goes here.
    let fingerprints = on_every_processor(&files, |(_, path)| fingerprint_of(path));
    for ((name, _), fingerprint) in files.into_iter().zip(fingerprints) {
        found.insert(name, fingerprint.map_err(|error| error.to_string()));
    }
    Ok(found)
}

/// What `sha256sum` prints for this file.
pub fn fingerprint_of(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = file.read(&mut piece)?;
        if read == 0 {
            return Ok(hex::encode(&hasher.finalize()));
        }
        hasher.update(&piece[..read]);
    }
}

/// Writes the list, one line for each file, as `sha256sum` does. One that is already there is not replaced: it is the one to compare
/// with.
pub fn save(found: &Found, list: &Path) -> Result<(), String> {
    let mut lines = Vec::new();
    for (name, fingerprint) in found.iter().filter(|(name, _)| !is_half_of(list, name)) {
        let name = escaped(name);
        let fingerprint = fingerprint
            .as_ref()
            .map_err(|error| format!("{}: {error}", String::from_utf8_lossy(&name)))?;
        // `sha256sum` marks this way a line whose name is written with \n or \\, but for a remark.
        let is_marked = name.contains(&b'\\') && !fingerprint.starts_with('#');
        let mark: &[u8] = if is_marked { b"\\" } else { b"" };
        // A dash alone is the keyboard for `sha256sum`, and `./-` the file of this name.
        let start: &[u8] = if name == b"-" { b"./" } else { b"" };
        lines.extend([mark, fingerprint.as_bytes(), b"  ", start, &name, b"\n"].concat());
    }
    write_new(list, Readers::Everybody, |file| file.write_all(&lines))
}

/// The list of last time.
pub fn read_list(list: &Path) -> io::Result<Fingerprints> {
    let bytes = fs::read(list).map_err(|error| named(list, &error))?;
    let mut fingerprints = Fingerprints::new();
    // The list of an empty folder has no line: whatever comes there is new.
    for (number, line) in (1..).zip(bytes.split_inclusive(|byte| *byte == b'\n')) {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        let (name, fingerprint) = read_line(line).ok_or_else(|| {
            let words = "not a fingerprint and a name";
            io::Error::other(format!("{}, line {number}: {words}", list.display()))
        })?;
        fingerprints.insert(name, fingerprint);
    }
    Ok(fingerprints)
}

/// How many files a list has: an empty folder is none.
pub fn count_of_files(list: &Fingerprints) -> usize {
    list.values().filter(|fingerprint| *fingerprint != EMPTY_FOLDER).count()
}

/// Whether nothing of the list is in this folder: it is the list of another one, or the disk is not there.
pub fn is_another_folder(saved: &Fingerprints, found: &Found) -> bool {
    let looks = looks_of(found);
    !saved.is_empty() && !saved.keys().any(|name| looks.contains(&look_of(name)))
}

/// One line for each file that is not as it was.
pub fn changes_between(saved: &Fingerprints, found: &Found) -> Vec<String> {
    let shown = |name: &[u8]| String::from_utf8_lossy(&escaped(name)).into_owned();
    let (looks_saved, looks_found) = (looks_of(saved), looks_of(found));
    let mut changes = Vec::new();
    let mut others = Others::new();
    for (name, fingerprint) in found.iter().filter(|(name, _)| !saved.contains_key(*name)) {
        others.entry(look_of(name)).or_default().push((name, fingerprint));
    }
    for (name, fingerprint) in saved {
        let found_here =
            found.get(name).or_else(|| take_the_same_look(&mut others, name, fingerprint));
        match found_here {
            None if holds_something(name, &looks_found) => {} // it was empty: what came is told below
            None if is_in_a_closed_folder(name, found) => {} // nobody knows, and the folder is told below
            None => changes.push(format!("gone: {}", shown(name))),
            Some(Err(error)) => changes.push(format!("cannot be read: {}: {error}", shown(name))),
            Some(Ok(other)) if other != fingerprint => {
                changes.push(format!("changed: {}", shown(name)));
            }
            Some(Ok(_)) => {}
        }
    }
    for (name, fingerprint) in others.into_values().flatten() {
        if let (Err(error), true) = (fingerprint, name.ends_with(b"/")) {
            changes.push(format!("cannot be read: {}: {error}", shown(name)));
            continue;
        }
        if holds_something(name, &looks_saved) {
            continue; // it is empty now: what went away is told above
        }
        let kind = match fingerprint.as_deref() {
            Ok(EMPTY_FOLDER) => "new empty folder",
            Ok(PIPE_OR_DEVICE) => "new pipe or device",
            Ok(fingerprint) if fingerprint.starts_with(LINK) => "new link",
            _ => "new",
        };
        changes.push(format!("{kind}: {}", shown(name)));
    }
    changes
}

/// Whether this name is that of a folder, and one of the others is in it.
fn holds_something(name: &[u8], looks: &BTreeSet<Vec<u8>>) -> bool {
    let folder = look_of(name);
    let first = looks.range(folder.clone()..).next();
    name.ends_with(b"/") && first.is_some_and(|first| first.starts_with(&folder))
}

/// Whether a folder that holds this name could not be opened.
fn is_in_a_closed_folder(name: &[u8], found: &Found) -> bool {
    let ends = (1..name.len()).filter(|end| name[end - 1] == b'/');
    ends.map(|end| &name[..end]).any(|folder| found.get(folder).is_some_and(Result::is_err))
}

/// What is not in the list under this very name, by the look of its name.
type Others<'found> = BTreeMap<Vec<u8>, Vec<(&'found Vec<u8>, &'found Result<String, String>)>>;

/// Some disks write an accent as a letter of its own, after the one that it goes on: the name looks the same, and has other bytes. So this
/// file may be the one of the list. Each is taken once: other disks keep two files that look the same.
fn take_the_same_look<'found>(
    others: &mut Others<'found>,
    name: &[u8],
    fingerprint: &str,
) -> Option<&'found Result<String, String>> {
    let same_look = others.get_mut(&look_of(name)).filter(|files| !files.is_empty())?;
    let is_it = |(_, found): &(_, &Result<String, String>)| found.as_deref() == Ok(fingerprint);
    let place = same_look.iter().position(is_it).unwrap_or(0);
    Some(same_look.remove(place).1)
}

fn looks_of<Value>(files: &BTreeMap<Vec<u8>, Value>) -> BTreeSet<Vec<u8>> {
    files.keys().map(|name| look_of(name)).collect()
}

/// The same for two names that nobody can tell apart on a screen.
fn look_of(name: &[u8]) -> Vec<u8> {
    let text = str::from_utf8(name);
    text.map_or_else(|_| name.to_vec(), |text| text.nfc().collect::<String>().into_bytes())
}

fn entries_of(folder: &Path) -> io::Result<Vec<(PathBuf, FileType)>> {
    fs::read_dir(folder)?
        .map(|entry| entry.and_then(|entry| Ok((entry.path(), entry.file_type()?))))
        .collect()
}

fn is_the_same_file(path: &Path, list: &Path) -> bool {
    let whole = |path: &Path| fs::canonicalize(path).ok();
    path.file_name() == list.file_name() && whole(path) == whole(list)
}

/// What a program that was stopped left of the list: `write_new` takes it away.
fn is_half_of(list: &Path, name: &[u8]) -> bool {
    let list = list.file_name().unwrap_or_default().as_encoded_bytes();
    let last = name.rsplit(|byte| *byte == b'/').next().unwrap_or_default();
    last.starts_with(list) && last.ends_with(BEING_WRITTEN.as_bytes())
}

/// `0f3a…  photos/sea.jpg`, or with ` *` in the middle, as `sha256sum` writes it on Windows. Our remarks have words before.
fn read_line(line: &[u8]) -> Option<(Vec<u8>, String)> {
    if let Some(line) = line.strip_prefix(LINK.as_bytes()) {
        let (fingerprint, name) = line.split_at_checked(FINGERPRINT_LETTERS)?;
        let (fingerprint, name) = (str::from_utf8(fingerprint).ok()?, name.strip_prefix(b"  ")?);
        return Some((unescaped(name), format!("{LINK}{fingerprint}")));
    }
    for mark in [EMPTY_FOLDER, PIPE_OR_DEVICE] {
        let name = line.strip_prefix(mark.as_bytes()).and_then(|name| name.strip_prefix(b"  "));
        if let Some(name) = name {
            return Some((unescaped(name), mark.to_owned()));
        }
    }
    let (is_escaped, line) = line.strip_prefix(b"\\").map_or((false, line), |rest| (true, rest));
    let (fingerprint, name) = line.split_at_checked(FINGERPRINT_LETTERS)?;
    let name = name.strip_prefix(b"  ").or_else(|| name.strip_prefix(b" *"))?;
    let name = name.strip_prefix(b"./").unwrap_or(name);
    let fingerprint = str::from_utf8(fingerprint).ok()?.to_ascii_lowercase();
    hex::decode(&fingerprint).ok()?;
    let name = if is_escaped { unescaped(name) } else { name.to_vec() };
    (!name.is_empty()).then_some((name, fingerprint))
}

/// A name may hold the end of a line. It is written `\n`, so that a line of the list is always one file.
fn escaped(name: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(name.len());
    for byte in name {
        match byte {
            b'\\' => text.extend(b"\\\\"),
            b'\n' => text.extend(b"\\n"),
            b'\r' => text.extend(b"\\r"),
            other => text.push(*other),
        }
    }
    text
}

fn unescaped(text: &[u8]) -> Vec<u8> {
    let mut name = Vec::with_capacity(text.len());
    let mut bytes = text.iter();
    while let Some(byte) = bytes.next() {
        let after_a_bar = (*byte == b'\\').then(|| bytes.next()).flatten();
        name.push(match after_a_bar {
            Some(b'n') => b'\n',
            Some(b'r') => b'\r',
            Some(other) => *other,
            None => *byte,
        });
    }
    name
}

fn named(path: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}
