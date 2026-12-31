//! A folder sealed with one line of text, and the proof that one of its files was there. What is sealed need not be files: rows of a table, the messages of
//! a day.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{self, Display};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

/// The line to publish, for a program that takes this module and not the crate.
pub use bitcoin2050_primitives::MerkleRoot;
use bitcoin2050_primitives::{Hash256, MerkleProof, Sha256, Txid, compute_merkle_root, hex};

const PIECE_BYTES: usize = 1 << 20;
/// Hashed before each file. Without it, two hashes of the tree side by side would pass for a file of 64 bytes.
const FILE_MARK: &[u8] = b"a file of a sealed batch\n";
const SALT_BYTES: usize = 32;
/// The first line of a proof. In a hundred years, somebody finds it without us, and the number says how to read what follows.
const PROOF_TITLE: &str = "a proof that a file was in a sealed batch, version 1";
/// Thirty lines are enough for a thousand million files.
const MAX_PROOF_BYTES: usize = 4096;
/// The last line of the list, with the SHA-256 of those above.
const CHECKSUM: &str = "checksum";

/// What you keep for yourself: enough to prove any file later, even once the folder has changed.
#[derive(Debug, PartialEq, Eq)]
pub struct Sealed {
    files: Vec<SealedFile>,
}

#[derive(Debug, PartialEq, Eq)]
struct SealedFile {
    name: String,
    salt: Salt,
    hash: Txid,
}

/// Drawn for each file, and given with its proof alone. A proof shows the hashes of other files: without a salt, somebody who
/// guesses what one of them says could check the guess.
type Salt = [u8; SALT_BYTES];

/// The place of a file among those of its batch. It is hashed with the file: when a row of the tree has an odd number of hashes, the last one counts twice,
/// and a proof could give it the place after the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    position: u32,
    count: u32,
}

impl Place {
    fn new(position: usize, count: usize) -> Option<Self> {
        let place = Self { position: position.try_into().ok()?, count: count.try_into().ok()? };
        (place.position < place.count).then_some(place)
    }
}

impl Sealed {
    /// Reads every file of `folder` and of those inside. A link to a file stands for this file.
    pub fn of_folder(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let sealed = Self::of(names_in(folder)?, |name| File::open(folder.join(name)));
        Ok(sealed.map_err(|error| format!("{}: {error}", folder.display()))?)
    }

    /// Seals whatever can be read, under names of one line. `open` gives the content of a name; it is called for one after the other.
    pub fn of<Content: Read>(
        names: Vec<String>,
        mut open: impl FnMut(&str) -> io::Result<Content>,
    ) -> Result<Self, Box<dyn Error>> {
        if names.is_empty() {
            return Err("there is nothing to seal".into());
        }
        let mut names_before = BTreeSet::new();
        for name in &names {
            // The list has a line for each, and a proof is asked for by its name.
            if name.contains(char::is_control) || !names_before.insert(name) {
                return Err(format!("{name:?}: give each a name of its own, of one line").into());
            }
        }
        let count = names.len();
        let mut files = Vec::with_capacity(count);
        for (position, name) in names.into_iter().enumerate() {
            let mut salt = Salt::default();
            getrandom::fill(&mut salt)?;
            let place = Place::new(position, count).ok_or("too many files for one line")?;
            let hash = open(&name).and_then(|content| hash_of(content, &salt, place));
            let hash = hash.map_err(|error| format!("{name}: {error}"))?;
            files.push(SealedFile { name, salt, hash });
        }
        Ok(Self { files })
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// The line to publish: hashes put together two by two, until one is left.
    pub fn line(&self) -> MerkleRoot {
        compute_merkle_root(&self.hashes()).root()
    }

    /// What to give with the file of that name.
    pub fn prove(&self, name: &str) -> Result<Proof, String> {
        let position = self.files.iter().position(|file| file.name == name);
        let position = position.ok_or_else(|| format!("{name}: no such file was sealed"))?;
        let place = Place::new(position, self.files.len());
        let branch = MerkleProof::for_item(&self.hashes(), position);
        let (place, branch) = place.zip(branch).ok_or("too many files for one line")?;
        Ok(Proof { salt: self.files[position].salt, place, branch })
    }

    fn hashes(&self) -> Vec<Txid> {
        self.files.iter().map(|file| file.hash).collect()
    }

    /// Refuses a list that is not, to the last letter, the one that was written: with one digit changed in a salt, it would give a proof that proves
    /// nothing, and whoever receives it would learn it years later.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let lines: Vec<&str> = text.trim_end().lines().collect();
        let mut files = Vec::new();
        if let [_line, between @ .., _checksum] = lines.as_slice() {
            for (number, line) in (2..).zip(between) {
                let file = SealedFile::from_text(line);
                files.push(file.ok_or_else(|| format!("line {number}: not a sealed file"))?);
            }
        }
        let sealed = Self { files };
        // The first line and the checksum are made again from the files.
        if sealed.files.is_empty() || !sealed.to_string().lines().eq(lines) {
            let words = "this is not a list of sealed files, or it is damaged: take another copy";
            return Err(words.to_owned());
        }
        Ok(sealed)
    }
}

/// The line to publish first, then one line for each file, then the checksum of all these.
impl Display for Sealed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut hasher = Sha256::new();
        let mut write = |line: &str| {
            hasher.update(line.as_bytes());
            formatter.write_str(line)
        };
        write(&format!("{}\n", self.line()))?;
        for SealedFile { name, salt, hash } in &self.files {
            write(&format!("{} {hash} {name}\n", hex::encode(salt)))?;
        }
        writeln!(formatter, "{CHECKSUM} {}", hex::encode(&hasher.finalize()))
    }
}

impl SealedFile {
    fn from_text(line: &str) -> Option<Self> {
        let (salt, rest) = line.split_once(' ')?;
        let (hash, name) = rest.split_once(' ')?;
        Some(Self { name: name.to_owned(), salt: read_salt(salt)?, hash: hash.parse().ok()? })
    }
}

/// What goes with a file, for whoever has the published line.
#[derive(Debug, PartialEq, Eq)]
pub struct Proof {
    salt: Salt,
    place: Place,
    /// The hashes beside the way up: ten for a thousand files, twenty for a million.
    branch: MerkleProof,
}

impl Proof {
    /// Whether this file was in the batch of that line, exactly as it is now.
    pub fn is_right(&self, file: &Path, line: &MerkleRoot) -> io::Result<bool> {
        let is_right = File::open(file).and_then(|content| self.is_right_for(content, line));
        is_right
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", file.display())))
    }

    /// The same for what is no file.
    pub fn is_right_for(&self, content: impl Read, line: &MerkleRoot) -> io::Result<bool> {
        Ok(self.branch.root_from(&hash_of(content, &self.salt, self.place)?) == *line)
    }

    /// `2 of 3`. True once the proof is right: the place is in the hash.
    pub fn place(&self) -> String {
        format!("{} of {}", u64::from(self.place.position) + 1, self.place.count)
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        // An editor or a mail may put spaces around a line, and empty lines below.
        let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let title = lines.next().filter(|_| text.len() <= MAX_PROOF_BYTES);
        if title != Some(PROOF_TITLE) {
            return Err("this is not a proof".to_owned());
        }
        let salt = lines.next().and_then(read_salt);
        let place = lines.next().and_then(Place::from_text);
        let (Some(salt), Some(place)) = (salt, place) else {
            return Err("this proof is damaged".to_owned());
        };
        let siblings: Result<Vec<Hash256>, _> = lines.map(str::parse).collect();
        let siblings = siblings.map_err(|error| error.to_string())?;
        let branch =
            MerkleProof::from_parts(place.position, siblings).ok_or("this proof is of no batch")?;
        Ok(Self { salt, place, branch })
    }
}

/// The title, the salt, the place of the file in the batch and how many files it has, then one hash a line.
impl Display for Proof {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "{PROOF_TITLE}\n{}", hex::encode(&self.salt))?;
        writeln!(formatter, "{} {}", self.place.position, self.place.count)?;
        for sibling in self.branch.siblings() {
            writeln!(formatter, "{sibling}")?;
        }
        Ok(())
    }
}

impl Place {
    fn from_text(line: &str) -> Option<Self> {
        let (position, count) = line.split_once(' ')?;
        Self::new(position.parse().ok()?, count.parse().ok()?)
    }
}

fn read_salt(text: &str) -> Option<Salt> {
    hex::decode(text).ok()?.try_into().ok()
}

/// `2026/invoice-41.pdf`, in the order of the names, so that the list is easy to read.
fn names_in(folder: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = Vec::new();
    let mut folders = vec![String::new()];
    while let Some(inside) = folders.pop() {
        let place = folder.join(&inside);
        let entries =
            fs::read_dir(&place).map_err(|error| format!("{}: {error}", place.display()))?;
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().into_string().ok();
            let name = name.filter(|name| !name.contains(char::is_control));
            let name = name.ok_or_else(|| {
                format!("{}: give this file a name that is a text of one line", path.display())
            })?;
            if entry.file_type()?.is_dir() {
                folders.push(format!("{inside}{name}/"));
            } else if fs::metadata(&path).is_ok_and(|target| target.is_file()) {
                names.push(format!("{inside}{name}"));
            } else {
                // The line is published once: a diploma that is not under it is found out years later.
                let words =
                    "this is no file, nor a link to one: put the file here, or take this away";
                return Err(format!("{}: {words}", path.display()).into());
            }
        }
    }
    names.sort();
    Ok(names)
}

/// The tree of the crate is that of the transactions of a block: the hash of a file takes the place of a `Txid`.
fn hash_of(mut content: impl Read, salt: &Salt, place: Place) -> io::Result<Txid> {
    let mut hasher = Sha256::new();
    hasher.update(FILE_MARK);
    hasher.update(salt);
    hasher.update(&place.position.to_be_bytes());
    hasher.update(&place.count.to_be_bytes());
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = content.read(&mut piece)?;
        if read == 0 {
            return Ok(Txid::from_hash(Hash256::from_first_sha256_pass(hasher)));
        }
        hasher.update(&piece[..read]);
    }
}
