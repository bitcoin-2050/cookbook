//! The list of a folder, under one signature: the SHA-256 of each file, its name, and those that may run.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use bitcoin2050_primitives::hex;
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};
use unicode_normalization::UnicodeNormalization;

use crate::files::{Readers, hash_of, named, read, write_new};
use crate::keys::SIGNATURE_BYTES;

/// Ties a signature to the lists of this program. Write your own.
pub const CONTEXT: &[u8] = b"list of a folder v1";
/// The last line of a signed list. `sha256sum -c` reads the lines of the files, and leaves those that start with `#`.
const SIGNATURE_LINE: &str = "# signature ";
/// Without this line, the list says nothing of the right to run: it was signed under Windows, for example.
const WITH_RIGHTS: &str = "# The right to run was looked at.";
const MAY_RUN: &str = "# may run: ";
const RUNS_AS_ITS_OWNER: &str = "# runs with the rights of its owner: ";
/// The name that `sha256sum` takes for the keyboard, and how a list writes a file that has it.
const KEYBOARD: &str = "-";
const IN_THE_PLACE_OF_THE_KEYBOARD: &str = "./-";

/// What macOS and Windows write by themselves in a folder that somebody opens. They are of no concern to who signed the others.
const FILES_OF_THE_SYSTEM: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];
/// In front of the name of a file, macOS writes there what a USB key cannot keep of it.
const BESIDE_A_FILE: &str = "._";
/// What they write at the root of a USB key. Deeper, a folder of this name is one of yours.
const FOLDERS_OF_THE_SYSTEM: [&str; 5] =
    [".Spotlight-V100", ".Trashes", ".fseventsd", "System Volume Information", "$RECYCLE.BIN"];

/// Each file under its name, from the folder. Sorted, so that a folder has one list.
pub type Files = BTreeMap<String, File>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// In hexadecimal.
    pub sha256: String,
    /// `None` when nobody knows: Windows has no such right.
    pub rights: Option<Rights>,
}

/// What somebody can do with a file besides reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rights {
    Read,
    Run,
    /// Or of its group: whoever starts it has then the rights of another account, those of the administrator perhaps.
    RunAsItsOwner,
}

#[derive(Default)]
pub struct Content {
    pub files: Files,
    /// The names of what the system wrote there. The signature says nothing of them: tell your user that they are there.
    pub left_aside: Vec<String>,
    /// What a list cannot say, each with its reason: all of them are told at once.
    refused: Vec<String>,
}

/// Signs what the folder holds now. Nothing is written in it: the signed list is a new file, that you keep beside.
pub fn sign(
    secret_key: &SecretKey,
    folder: &Path,
    signed: &Path,
) -> Result<Content, Box<dyn Error>> {
    let content = content_of(folder)?;
    if content.files.is_empty() {
        // A USB key that is not in, for example: a signature would say that all is well.
        return Err(named(folder, &"there is no file in it, and nothing was signed").into());
    }
    let mut list = String::new();
    for (name, file) in &content.files {
        writeln!(list, "{}  {}", file.sha256, in_a_list(name))?;
    }
    if content.files.values().all(|file| file.rights.is_some()) {
        writeln!(list, "{WITH_RIGHTS}")?;
    }
    for (name, file) in &content.files {
        match file.rights {
            Some(Rights::Run) => writeln!(list, "{MAY_RUN}{name}")?,
            Some(Rights::RunAsItsOwner) => writeln!(list, "{RUNS_AS_ITS_OWNER}{name}")?,
            Some(Rights::Read) | None => {}
        }
    }
    let signature = sign_stateless(list.as_bytes(), CONTEXT, secret_key, None)?;
    writeln!(list, "{SIGNATURE_LINE}{}", hex::encode(signature.as_bytes()))?;
    write_new(signed, Readers::Everybody, |file| file.write_all(list.as_bytes()))?;
    Ok(content)
}

/// The files that were signed. Nothing of the list is believed before its signature is checked.
pub fn read_signed(public_key: &[u8], signed: &Path) -> Result<Files, Box<dyn Error>> {
    let not_ours = || named(signed, &"this is not a list that was signed here");
    // Its end says it: a film of ten gigabytes in its place is not read.
    if !ends_with_a_signature(signed).map_err(|error| named(signed, &error))? {
        return Err(not_ours().into());
    }
    let text = read(signed)?;
    let text = str::from_utf8(&text).map_err(|_| not_ours())?;
    let (list, signature) = text.rsplit_once(SIGNATURE_LINE).ok_or_else(not_ours)?;
    let signature = hex::decode(signature.trim_end()).map_err(|_| not_ours())?;
    verify(list.as_bytes(), &signature, CONTEXT, public_key)
        .map_err(|error| named(signed, &error.explanation()))?;

    files_of(list).ok_or_else(|| not_ours().into())
}

fn files_of(list: &str) -> Option<Files> {
    let mut files = Files::new();
    for line in list.lines() {
        if line == WITH_RIGHTS {
            for file in files.values_mut() {
                file.rights = Some(Rights::Read);
            }
        } else if let Some(name) = line.strip_prefix(MAY_RUN) {
            files.get_mut(name)?.rights = Some(Rights::Run);
        } else if let Some(name) = line.strip_prefix(RUNS_AS_ITS_OWNER) {
            files.get_mut(name)?.rights = Some(Rights::RunAsItsOwner);
        } else {
            let (sha256, name) = line.split_once("  ")?;
            let name = if name == IN_THE_PLACE_OF_THE_KEYBOARD { KEYBOARD } else { name };
            files.insert(name.to_owned(), File { sha256: sha256.to_owned(), rights: None });
        }
    }
    Some(files)
}

/// `sha256sum` would wait for what you type in the place of a file that has this name.
fn in_a_list(name: &str) -> &str {
    if name == KEYBOARD { IN_THE_PLACE_OF_THE_KEYBOARD } else { name }
}

fn ends_with_a_signature(signed: &Path) -> io::Result<bool> {
    let line_bytes = SIGNATURE_LINE.len() + 2 * SIGNATURE_BYTES + 1;
    let mut file = fs::File::open(signed)?;
    let Some(start) = file.metadata()?.len().checked_sub(line_bytes as u64) else {
        return Ok(false);
    };
    file.seek(SeekFrom::Start(start))?;
    let mut line = vec![0; SIGNATURE_LINE.len()];
    file.read_exact(&mut line)?;
    Ok(line == SIGNATURE_LINE.as_bytes())
}

/// What is no longer as it was signed, a line for each file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Differences {
    pub contents: Vec<String>,
    /// The files that may run now and could not, and the other way round.
    pub rights: Vec<String>,
}

pub fn differences(signed: &Files, found: &Files) -> Differences {
    let mut differences = Differences::default();
    let twins: BTreeSet<String> = looks_of_two(signed).chain(looks_of_two(found)).collect();
    let mut others = Others::new();
    for (name, file) in found.iter().filter(|(name, _)| !signed.contains_key(*name)) {
        others.entry(look_of(name)).or_default().push((name, file));
    }
    for (name, file) in signed {
        let other = found.get(name).or_else(|| take_the_same_look(&mut others, name, file));
        let name = shown(name, &twins);
        let Some(other) = other else {
            differences.contents.push(format!("removed: {name}"));
            continue;
        };
        if other.sha256 != file.sha256 {
            differences.contents.push(format!("changed: {name}"));
        }
        if let Some(change) = change_of_rights(file.rights, other.rights) {
            differences.rights.push(format!("{change}: {name}"));
        }
    }
    let added = others.values().flatten();
    differences.contents.extend(added.map(|(name, _)| format!("added: {}", shown(name, &twins))));
    differences
}

fn change_of_rights(signed: Option<Rights>, found: Option<Rights>) -> Option<&'static str> {
    match (signed?, found?) {
        (Rights::Read, Rights::Run) => Some("may run now"),
        (Rights::Read | Rights::Run, Rights::RunAsItsOwner) => {
            Some("runs with the rights of its owner now")
        }
        (Rights::RunAsItsOwner, Rights::Run) => Some("runs no more with the rights of its owner"),
        (Rights::Run | Rights::RunAsItsOwner, Rights::Read) => Some("may not run any more"),
        _ => None,
    }
}

/// The files whose very name was not signed, under the look of this name.
type Others<'files> = BTreeMap<String, Vec<(&'files String, &'files File)>>;

/// Some disks write an accent as a letter of its own, after the one that it goes on: the name looks the same, and has other bytes. So this file
/// may be the one that was signed. Each is taken once: other disks keep two files that look the same, and the second one was added.
fn take_the_same_look<'files>(
    others: &mut Others<'files>,
    name: &str,
    file: &File,
) -> Option<&'files File> {
    let same_look = others.get_mut(&look_of(name)).filter(|files| !files.is_empty())?;
    let place = same_look.iter().position(|(_, found)| found.sha256 == file.sha256).unwrap_or(0);
    Some(same_look.remove(place).1)
}

/// The name with each accent and its letter in one.
fn look_of(name: &str) -> String {
    name.nfc().collect()
}

/// The looks that two names of this folder have.
fn looks_of_two(files: &Files) -> impl Iterator<Item = String> + '_ {
    let mut seen = BTreeSet::new();
    files.keys().map(|name| look_of(name)).filter(move |look| !seen.insert(look.clone()))
}

/// Two names that nobody tells apart on a screen are shown with the numbers of their letters.
fn shown(name: &str, twins: &BTreeSet<String>) -> String {
    if !twins.contains(&look_of(name)) {
        return name.to_owned();
    }
    let mut letters = String::new();
    for letter in name.chars() {
        if letter.is_ascii() {
            letters.push(letter);
        } else {
            letters.extend(letter.escape_unicode());
        }
    }
    format!("{name}, written {letters}: another name looks the same")
}

pub fn content_of(folder: &Path) -> Result<Content, Box<dyn Error>> {
    let mut content = Content::default();
    add_files(folder, "", &mut content)?;
    if !content.refused.is_empty() {
        content.refused.sort();
        return Err(content.refused.join("\n").into());
    }
    content.left_aside.sort();
    Ok(content)
}

/// `prefix` is the place of `folder` in the one that is signed, with `/` on every system.
fn add_files(folder: &Path, prefix: &str, content: &mut Content) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let entry = entry.map_err(|error| named(folder, &error))?;
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| !name.contains(is_ambiguous)) else {
            content.refused.push(named(&path, &"this name cannot be written in a list"));
            continue;
        };
        let kind = entry.file_type().map_err(|error| named(&path, &error))?;
        let is_of_the_system = if kind.is_dir() {
            prefix.is_empty() && FOLDERS_OF_THE_SYSTEM.contains(&name)
        } else {
            FILES_OF_THE_SYSTEM.contains(&name) || name.starts_with(BESIDE_A_FILE)
        };
        let name = format!("{prefix}{name}");
        if is_of_the_system {
            content.left_aside.push(name);
        } else if kind.is_dir() {
            add_files(&path, &format!("{name}/"), content)?;
        } else if kind.is_file() && !content.refused.is_empty() {
            // Nothing will be signed: whoever waits for the list of what is refused does not wait for the SHA-256 of a film.
        } else if kind.is_file() {
            let sha256 = hex::encode(&hash_of(&path)?.1);
            #[cfg(unix)]
            let rights = Some(rights_of(&entry).map_err(|error| named(&path, &error))?);
            #[cfg(not(unix))]
            let rights = None;
            content.files.insert(name, File { sha256, rights });
        } else {
            // Left out in silence, it would be found "as it was signed" whatever it became.
            content.refused.push(named(&path, &"a link, or something else that is not a file"));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn rights_of(file: &fs::DirEntry) -> io::Result<Rights> {
    const ANYBODY_RUNS: u32 = 0o111;
    const AS_THE_OWNER_OR_THE_GROUP: u32 = 0o6000;
    let mode = std::os::unix::fs::PermissionsExt::mode(&file.metadata()?.permissions());
    Ok(if mode & AS_THE_OWNER_OR_THE_GROUP != 0 {
        Rights::RunAsItsOwner
    } else if mode & ANYBODY_RUNS != 0 {
        Rights::Run
    } else {
        Rights::Read
    })
}

/// A line end in a name would make two lines of one, and `sha256sum` reads `\` in its own way.
fn is_ambiguous(character: char) -> bool {
    character.is_control() || character == '\\'
}
