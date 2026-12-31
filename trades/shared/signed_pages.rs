//! A binder of signed pages. Each page says whose it is, has a number, holds the seal of the page before it, and is signed. One that is
//! damaged is named, and the others are still read.

#![allow(dead_code, reason = "a program that only reads writes no page")]

use std::fs::{self, File, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

use crate::files::{Readers, named, open_lock, read_small, replace, write_new};

/// Ties a signature to the binders of this company, so that it is worth nothing anywhere else. Write your own.
const CONTEXT: &[u8] = b"signed pages of my-company v1";
const FIRST_LINE: &str = "signed page v1";
const PAGE: &str = "page";
pub const LOCK: &str = "lock";
/// The public key that signs the pages, from the first one on.
const SIGNER: &str = "signer.public";
/// The number of the last page and its seal, as they were when it was written. When the disk damages that page, the next one follows what it was, and not what
/// it is: once the good page is back from a copy, both are good.
const LAST_SEAL: &str = "last.seal";
const MOST_LINE_FILE_BYTES: usize = 4_096;
const DAMAGED: &str = "it was changed, or was not signed by this key";
/// What the page before the first one has in the place of a seal.
const NOTHING_BEFORE: Seal = [0; 32];
const MOST_PAGE_BYTES: usize = 64 << 20;
/// What a page holds of yours, beside its first lines and its signature: `day_book.rs` makes as many pages as a long day needs.
pub const MOST_BODY_BYTES: usize = if cfg!(test) { 1 << 20 } else { 63 << 20 };
/// Of a signature of SHRINCS that is made without a state: always the same, at the end of the page.
const SIGNATURE_BYTES: usize = 5_777;
/// How long a program waits for the one that has the binder.
const PATIENCE: Duration = Duration::from_secs(2);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(5);

/// The SHA-256 of a page without its signature. It stands for this page and for all those before it.
pub type Seal = [u8; 32];

#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub number: u64,
    pub body: Vec<u8>,
    pub seal: Seal,
    previous: Seal,
}

impl Page {
    /// Believes nothing of the page before its signature is good.
    pub fn from_bytes(bytes: &[u8], owner: &str, public_key: &[u8]) -> Result<Self, String> {
        let length = bytes.len().checked_sub(SIGNATURE_BYTES).ok_or("it was cut")?;
        let (signed, signature) = bytes.split_at(length);
        let seal = Sha256::digest(signed);
        verify(&seal, signature, CONTEXT, public_key).map_err(|_| DAMAGED)?;
        let mut parts = signed.splitn(5, |letter| *letter == b'\n');
        let mut line = || parts.next().and_then(|line| str::from_utf8(line).ok()).ok_or(DAMAGED);
        if line()? != FIRST_LINE {
            return Err("it is of another kind".to_owned());
        }
        let whose = line()?;
        if whose != owner {
            return Err(format!("it is of {whose}, not of {owner}"));
        }
        let number = line()?.parse().map_err(|_| DAMAGED)?;
        let previous = hex::decode(line()?).ok().and_then(|seal| seal.try_into().ok());
        let previous = previous.ok_or(DAMAGED)?;
        let body = parts.next().ok_or(DAMAGED)?.to_vec();
        Ok(Self { number, body, seal, previous })
    }
}

/// Two programs that begin in the same second both do their work, one after the other.
fn take_turn(lock: &File) -> Result<(), String> {
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::Error(error)) => return Err(error.to_string()),
            Err(TryLockError::WouldBlock) if start.elapsed() >= PATIENCE => {
                return Err("another program writes in it".to_owned());
            }
            Err(TryLockError::WouldBlock) => thread::sleep(TIME_BETWEEN_TRIES),
        }
    }
}

/// A binder to add pages to, held until it is dropped.
pub struct Binder {
    folder: PathBuf,
    owner: String,
    last_number: u64,
    /// That of its bytes, as they are now.
    last_seal: Seal,
    noted_seal: Option<Seal>,
    _alone: File,
}

impl Binder {
    /// Opens the binder, or begins one. The last page alone is read: a year of pages does not slow down the next one.
    pub fn open(folder: &Path, owner: &str) -> Result<Self, String> {
        if owner.is_empty() || owner.contains(char::is_control) {
            return Err(format!("{owner:?}: the name of the owner is one line"));
        }
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        let alone = open_lock(&folder.join(LOCK)).map_err(|error| named(folder, &error))?;
        take_turn(&alone).map_err(|why| named(folder, &why))?;
        let last_number = last_number(folder)?;
        // A last page that a disk has damaged does not make the next ones impossible: whoever reads the binder is told which page is bad, and that
        // the next one is good.
        let last_seal = match last_number {
            0 => NOTHING_BEFORE,
            number => seal_of(&read_small(&page_file(folder, number), MOST_PAGE_BYTES)?),
        };
        Ok(Self {
            folder: folder.to_owned(),
            owner: owner.to_owned(),
            last_number,
            last_seal,
            noted_seal: noted_seal(folder, last_number),
            _alone: alone,
        })
    }

    pub fn count(&self) -> u64 {
        self.last_number
    }

    /// Signs a page and writes it, on the disk before you are told: whole, or not there. Gives its seal. The key must be the one of the pages before: one that
    /// was taken for another would make a page that nobody believes, and that stops all those who read it.
    pub fn add(&mut self, body: &[u8], secret_key: &SecretKey) -> Result<Seal, String> {
        let public_key = secret_key.public_key().to_bytes();
        self.refuse_another_key(&public_key)?;
        let number = self.last_number + 1;
        let previous = hex::encode(&self.seal_to_follow(&public_key));
        let head = format!("{FIRST_LINE}\n{}\n{number}\n{previous}\n", self.owner);
        let signed = [head.as_bytes(), body].concat();
        if signed.len() + SIGNATURE_BYTES > MOST_PAGE_BYTES {
            return Err(format!("a page of {} bytes is too long: make two of it", body.len()));
        }
        let seal = Sha256::digest(&signed);
        let signature = sign_stateless(&seal, CONTEXT, secret_key, None);
        let signature = signature.map_err(|error| error.to_string())?;
        write_new(&page_file(&self.folder, number), Readers::Everybody, |file| {
            file.write_all(&signed)?;
            file.write_all(signature.as_bytes())
        })?;
        (self.last_number, self.last_seal, self.noted_seal) = (number, seal, Some(seal));
        // Without these two, the pages themselves say whose key signs here, and what the last one is.
        begin_with_key(&self.folder, &public_key).ok();
        let line = format!("{number} {}\n", hex::encode(&seal));
        replace(&self.folder.join(LAST_SEAL), Readers::Everybody, line.as_bytes()).ok();
        Ok(seal)
    }

    /// A good page speaks for itself, whatever the note says. In the place of a damaged one, the note says what it was.
    fn seal_to_follow(&self, public_key: &[u8]) -> Seal {
        let Some(noted) = self.noted_seal.filter(|noted| *noted != self.last_seal) else {
            return self.last_seal;
        };
        let is_good = read_page(&self.folder, self.last_number, &self.owner, public_key).is_ok();
        if is_good { self.last_seal } else { noted }
    }
}

/// Says whose key will sign here, when the binder begins: the first page has none before it, and a key that was taken for another would sign them all, evening
/// after evening. Nothing new when it was said already; another key is refused.
pub fn begin_with_key(folder: &Path, public_key: &[u8]) -> Result<(), String> {
    if let Some(signer) = signer_of(folder)? {
        let is_the_same = signer == public_key;
        return is_the_same.then_some(()).ok_or_else(|| not_its_key(folder));
    }
    fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
    let line = hex::encode(public_key) + "\n";
    write_new(&folder.join(SIGNER), Readers::Everybody, |file| file.write_all(line.as_bytes()))
}

/// Nothing when nobody has said it, or when the disk has damaged it.
fn signer_of(folder: &Path) -> Result<Option<Vec<u8>>, String> {
    let path = folder.join(SIGNER);
    if !path.exists() {
        return Ok(None);
    }
    let line = read_small(&path, MOST_LINE_FILE_BYTES)?;
    Ok(str::from_utf8(&line).ok().and_then(|line| hex::decode(line.trim_end()).ok()))
}

fn not_its_key(folder: &Path) -> String {
    named(folder, &format!("this is not the key that signs here: {SIGNER} says which one does"))
}

impl Binder {
    /// What was said when the binder began, or else its pages. Either may be damaged: one page that this key has signed is enough, and it need not be the last.
    fn refuse_another_key(&self, public_key: &[u8]) -> Result<(), String> {
        let signer = signer_of(&self.folder)?;
        let is_ours = |number| read_page(&self.folder, number, &self.owner, public_key).is_ok();
        let begins = signer.is_none() && self.last_number == 0;
        let is_said = signer.as_deref() == Some(public_key);
        if begins || is_said || (1..=self.last_number).rev().any(is_ours) {
            return Ok(());
        }
        if signer.is_some() {
            return Err(not_its_key(&self.folder));
        }
        let owner = &self.owner;
        let why =
            format!("this is not the key of {owner}: it signed none of the pages that are here");
        Err(named(&self.folder, &why))
    }
}

/// Nothing in a binder of before, or when the power went between a page and its note: the note is then that of another page.
fn noted_seal(folder: &Path, last_number: u64) -> Option<Seal> {
    let line = read_small(&folder.join(LAST_SEAL), MOST_LINE_FILE_BYTES).ok()?;
    let (number, seal) = str::from_utf8(&line).ok()?.trim_end().split_once(' ')?;
    let is_of_the_last = number.parse() == Ok(last_number);
    is_of_the_last.then(|| hex::decode(seal).ok()?.try_into().ok()).flatten()
}

fn seal_of(page: &[u8]) -> Seal {
    Sha256::digest(&page[..page.len().saturating_sub(SIGNATURE_BYTES)])
}

/// `000012.page`.
pub fn page_file(folder: &Path, number: u64) -> PathBuf {
    folder.join(format!("{number:06}.{PAGE}"))
}

/// The number of the last page, 0 for a binder without a page.
pub fn last_number(folder: &Path) -> Result<u64, String> {
    let entries = fs::read_dir(folder).map_err(|error| named(folder, &error))?;
    let mut last = 0;
    for entry in entries {
        let path = entry.map_err(|error| named(folder, &error))?.path();
        let number = path.file_stem().and_then(|name| name.to_str()?.parse::<u64>().ok());
        if let Some(number) = number.filter(|_| path.extension().is_some_and(|end| end == PAGE)) {
            last = last.max(number);
        }
    }
    Ok(last)
}

/// Gives each page in its order, or why it cannot be believed, from the first to the last one that is there.
pub fn each_page(
    folder: &Path,
    owner: &str,
    public_key: &[u8],
    mut see: impl FnMut(u64, Result<Page, String>),
) -> Result<(), String> {
    let mut before = Some(NOTHING_BEFORE);
    for number in 1..=last_number(folder)? {
        let page = read_page(folder, number, owner, public_key);
        let seal = page.as_ref().ok().map(|page| page.seal);
        see(number, page.and_then(|page| follows(page, before)));
        before = seal;
    }
    Ok(())
}

/// One page, without looking at those around it.
pub fn read_page(
    folder: &Path,
    number: u64,
    owner: &str,
    public_key: &[u8],
) -> Result<Page, String> {
    let path = page_file(folder, number);
    if !path.exists() {
        return Err("it is missing".to_owned());
    }
    let page = Page::from_bytes(&read_small(&path, MOST_PAGE_BYTES)?, owner, public_key)?;
    // A page may have been given the name of another one.
    if page.number != number {
        return Err(format!("it is page {} in its place", page.number));
    }
    Ok(page)
}

/// Whether the page holds the seal of the one before it. When that one was bad, nobody can tell.
fn follows(page: Page, before: Option<Seal>) -> Result<Page, String> {
    if before.is_some_and(|seal| seal != page.previous) {
        return Err(format!("it does not follow page {} as it is here", page.number - 1));
    }
    Ok(page)
}
