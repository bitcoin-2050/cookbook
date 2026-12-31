//! A register of files, where each page holds the seal of the page before.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::mem;
use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf};

use bitcoin2050_block_files::{
    BlockFileNumber, BlockHash, FileEnd, IndexedBlock, NetworkMagic, ObfuscationKey,
    RECORD_HEADER_SIZE_BYTES, ScanError, encode_record, scan_file,
};
use bitcoin2050_primitives::{BlockHeader, Hash256, MerkleRoot, Sha256};

use crate::given_files::{files_in, open_file};
use crate::whole_file::{open_ours, remove_unfinished, with_ending, write_whole};

/// What our pages start with, so that nothing takes them for blocks of Bitcoin.
const OUR_PAGES: NetworkMagic = NetworkMagic::from_bytes(*b"SEAL");
const MARK_BYTES: usize = 4;
const HEADER_BYTES: usize = 80;
const HASH_BYTES: usize = 32;
/// Far above a page: the name of a file is the longest part of it.
const LARGEST_PAGE_BYTES: usize = 1 << 17;
/// What every header starts with, in its four bytes. The name of a file has no zero in it: it never looks like a page.
const PAGE_VERSION: i32 = 1;
/// The register has no miners: each page weighs the same.
const LEAST_WORK_BITS: u32 = 0x207f_ffff;
/// How much of a file is in memory at a time.
const PIECE_BYTES: usize = 1 << 17;

/// The end of the name of what was cut, before the place where it was in the register.
const PUT_APART: &str = ".cut-at-";

/// A register that is open to add files. Nobody else adds one meanwhile.
pub struct Register {
    /// Its whole name.
    path: PathBuf,
    folder: PathBuf,
    _turn: File,
    /// Every page, those of `new` too.
    bytes: Vec<u8>,
    /// The pages that are not on the disk yet.
    new: Vec<Page>,
    last_seal: BlockHash,
    /// What the last page of each file says of it.
    latest: HashMap<String, [u8; HASH_BYTES]>,
    /// What stood after the last page, when something did.
    pub put_apart: Option<PutApart>,
}

/// Bytes that were at the end of the register, and are in a file of their own now.
#[derive(Debug)]
pub struct PutApart {
    pub file: PathBuf,
    /// The start of a page: the register was cut there. Otherwise these bytes come from somewhere else, an editor of texts that added an
    /// end of line for example.
    pub is_half_a_page: bool,
}

/// What a page says of a file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Entry {
    /// Its name, from the folder of the register, with `/` on every system.
    pub file: String,
    /// The SHA-256 of what it holds.
    pub content_hash: [u8; HASH_BYTES],
}

impl Register {
    /// Opens the register `path`, or starts it. It waits for another program that is adding files to it.
    pub fn open(path: &Path) -> Result<Self, Box<dyn Error>> {
        let named = |error: io::Error| format!("{}: {error}", path.display());
        // The lock is a file beside, empty: Windows lets nobody read a file that is locked.
        let turn = open_ours(&with_ending(path, ".lock"), OpenOptions::new().write(true));
        let turn = turn.map_err(named)?;
        turn.lock().map_err(named)?;
        remove_unfinished(path)?; // the power failed while it was written: the register is as it was before
        let mut bytes = read_ours(path).map_err(named)?;

        let Reading { pages, sound_bytes, rest } = read_pages(&bytes, path)?;
        let is_half_a_page = rest == Rest::HalfAPage;
        let mut put_apart = None;
        if rest != Rest::Nothing {
            let file = keep_apart(&bytes.split_off(sound_bytes), sound_bytes, path)?;
            put_apart = Some(PutApart { file, is_half_a_page });
            write_whole(path, &bytes)?;
        }
        let folder = folder_of(path).map_err(named)?;
        let new_name = folder.join(path.file_name().ok_or("give the register a name")?);
        Ok(Self {
            path: fs::canonicalize(path).unwrap_or(new_name), // a new one is not there yet
            folder,
            _turn: turn,
            bytes,
            new: Vec::new(),
            last_seal: pages.last().map_or(BlockHash::default(), |page| page.seal),
            latest: pages
                .into_iter()
                .map(|page| (page.entry.file, page.entry.content_hash))
                .collect(),
            put_apart,
        })
    }

    /// `given`, or every file of this folder. The register and its lock may be in the folder: they are passed over.
    pub fn files_in(&self, given: &Path) -> impl Iterator<Item = Result<PathBuf, String>> + use<> {
        let register = self.path.clone();
        let ours = [register.clone(), with_ending(&register, ".lock")];
        let given = given.to_owned();
        files_in(&given).filter(move |file| {
            let is_ours = |file| {
                ours.iter().any(|our| is_the_same(file, our)) || was_put_apart_from(file, &register)
            };
            file.as_ref().map_or(true, |file| *file == given || !is_ours(file))
        })
    }

    /// Reads `file` whole, for its page. An error is about this file alone: the others can still be added.
    pub fn entry_of(&self, file: impl AsRef<Path>) -> Result<Entry, Box<dyn Error>> {
        let file = file.as_ref();
        let shown = file.display();
        if is_the_same(file, &self.path) || (file.is_symlink() && leads_to(file, &self.path)) {
            return Err(
                format!("{shown}: the register cannot hold itself, each page changes it").into()
            );
        }
        let content_hash = hash_of(file).map_err(|error| format!("{shown}: {error}"))?;
        let name = self.name_of(file).map_err(|error| format!("{shown}: {error}"))?;
        let name = name.to_str().ok_or_else(|| format!("{shown}: its name is not UTF-8"))?;
        // Written on Windows, read on Linux: the same name.
        Ok(Entry { file: name.replace(MAIN_SEPARATOR_STR, "/"), content_hash })
    }

    /// The name of a file starts from the folder of the register: both can move together. Outside of this folder, it is whole. A link keeps
    /// the name that you gave.
    fn name_of(&self, file: &Path) -> io::Result<PathBuf> {
        let mut whole = std::path::absolute(file)?;
        if whole.components().any(|part| part == Component::ParentDir) {
            whole = folder_of(&whole)?.join(whole.file_name().unwrap_or_default());
        }
        if let Ok(name) = whole.strip_prefix(&self.folder) {
            return Ok(name.to_owned());
        }
        // A link may lead to this folder too.
        let start = whole.ancestors().skip(1).find(|folder| leads_to(folder, &self.folder));
        let name = start.and_then(|start| whole.strip_prefix(start).ok());
        Ok(name.unwrap_or(&whole).to_owned())
    }

    /// Whether the last page of this file says what it is now.
    pub fn holds(&self, entry: &Entry) -> bool {
        self.latest.get(&entry.file) == Some(&entry.content_hash)
    }

    /// Whether the last page of this file says something else. It was changed, or this is a new version that somebody made.
    pub fn holds_another(&self, entry: &Entry) -> bool {
        self.latest.get(&entry.file).is_some_and(|held| *held != entry.content_hash)
    }

    /// Adds a page, which holds the seal of the one before. `now` is in seconds since 1970. Nothing is on the disk before `keep`.
    pub fn add(&mut self, entry: Entry, now: u32) -> Result<(), Box<dyn Error>> {
        let body = [&entry.content_hash, entry.file.as_bytes()].concat();
        let header = BlockHeader {
            version: PAGE_VERSION,
            previous_block_hash: self.last_seal,
            merkle_root: root_of(&body),
            time: now,
            bits: LEAST_WORK_BITS,
            nonce: 0,
        };
        self.bytes.extend(encode_record(OUR_PAGES, &[header.encode(), body].concat())?);
        self.last_seal = header.block_hash();
        self.latest.insert(entry.file.clone(), entry.content_hash);
        self.new.push(Page { time: now, entry, seal: self.last_seal });
        Ok(())
    }

    /// Writes the new pages down to the disk, all at once, and gives them with their seals. If the power fails meanwhile, the register is as
    /// it was before: it takes its name once it is whole.
    pub fn keep(&mut self) -> Result<Vec<Page>, String> {
        if !self.new.is_empty() {
            write_whole(&self.path, &self.bytes)?;
        }
        Ok(mem::take(&mut self.new))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Unchanged,
    Changed,
    /// Another page, that your seal covers too, holds what this file became.
    Replaced {
        /// The day of that page.
        time: u32,
    },
    /// It is gone, or cannot be read.
    Unreadable(String),
}

/// A page of the register, as it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The day when the file was added, as the computer had it.
    pub time: u32,
    pub entry: Entry,
    /// The hash of this page, which holds the seal of the one before.
    pub seal: BlockHash,
}

impl Page {
    pub fn file(&self) -> &str {
        &self.entry.file
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub page: Page,
    pub state: State,
    /// Whether your seal answers for it: a file added later has no more than the word of the register.
    pub is_covered: bool,
}

/// What stands after the last whole page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    Nothing,
    /// The register was cut there: this page is lost, and maybe others after it.
    HalfAPage,
    /// What was never a page. An editor of texts adds an end of line, for example.
    SomethingElse,
}

/// The pages of a register, as they were read.
#[derive(Debug)]
pub struct Reading {
    /// From the first one.
    pub pages: Vec<Page>,
    /// Where the last whole page ends.
    sound_bytes: usize,
    pub rest: Rest,
}

/// This is what the register says of itself: only a seal that was sent away proves it.
pub fn list(register: &Path) -> Result<Reading, Box<dyn Error>> {
    // Once, whole: on the disk of somebody else, a second reading could give other pages than those that were checked.
    let mut bytes = Vec::new();
    let read = open_file(register).and_then(|mut file| file.read_to_end(&mut bytes));
    read.map_err(|error| format!("{}: {error}", register.display()))?;
    read_pages(&bytes, register)
}

/// Compares each file with the register, and calls `say` for each. An error when `seal` is of no page: then the register is another
/// one, or somebody rewrote it.
pub fn check(
    register: &Path,
    seal: &BlockHash,
    mut say: impl FnMut(Checked) -> io::Result<()>,
) -> Result<Rest, Box<dyn Error>> {
    let Reading { pages, rest, .. } = list(register)?;
    let last_covered = pages
        .iter()
        .position(|page| page.seal == *seal)
        .ok_or("no page has this seal: the register was rewritten, or it is another one")?;
    let replaced = days_of_replacement(&pages, last_covered);
    let folder = folder_of(register)?;
    for ((number, page), replaced) in pages.into_iter().enumerate().zip(replaced) {
        let state = match replaced {
            Some(time) => State::Replaced { time },
            None => state_of(&folder.join(page.file()), &page.entry.content_hash),
        };
        say(Checked { page, state, is_covered: number <= last_covered })?;
    }
    Ok(rest)
}

/// For each page, the day when another one said something else of the same file. A page that the seal does not answer for replaces none of those
/// that it does.
fn days_of_replacement(pages: &[Page], last_covered: usize) -> Vec<Option<u32>> {
    let mut next_of: HashMap<&str, usize> = HashMap::new();
    let mut days = vec![None; pages.len()];
    for (number, page) in pages.iter().enumerate().rev() {
        if number == last_covered {
            next_of.clear();
        }
        days[number] = next_of.insert(page.file(), number).and_then(|next| {
            // The same file added twice: what became of it later is on the pages after.
            if pages[next].entry == page.entry { days[next] } else { Some(pages[next].time) }
        });
    }
    days
}

fn state_of(file: &Path, expected: &[u8; HASH_BYTES]) -> State {
    match hash_of(file) {
        Ok(now) if now == *expected => State::Unchanged,
        Ok(_) => State::Changed,
        // The words of the system are not the same everywhere.
        Err(error) if error.raw_os_error().is_some() => State::Unreadable(error.kind().to_string()),
        Err(error) => State::Unreadable(error.to_string()),
    }
}

/// Goes through the pages of the file `path`: each must hold the seal of the one before it, and the hash of what it says. A last page that is not whole is
/// left out. A file without a page is no register, unless its first one was cut.
fn read_pages(bytes: &[u8], path: &Path) -> Result<Reading, Box<dyn Error>> {
    let mut scan = scan_file(bytes, BlockFileNumber(0), ObfuscationKey::NONE, OUR_PAGES);
    let mut rest = Rest::Nothing;
    let mut sound_bytes = match scan.end {
        FileEnd::Complete => bytes.len(),
        // The place of a page, reserved and never filled.
        FileEnd::PreallocatedTail { offset_bytes } => {
            rest = Rest::HalfAPage;
            usize::try_from(offset_bytes)?
        }
        FileEnd::Damaged(ScanError { offset_bytes, .. }) | FileEnd::Leftover { offset_bytes } => {
            let start = usize::try_from(offset_bytes)?;
            let after = bytes.get(start..).unwrap_or_default();
            rest = match after {
                _ if is_unfinished(after) => Rest::HalfAPage,
                _ if is_from_elsewhere(after) => Rest::SomethingElse,
                _ => {
                    let number = scan.blocks.len() + 1;
                    return Err(format!("page {number} of the register was changed").into());
                }
            };
            start
        }
    };
    // It may have its size, and zeros where the disk had no time to write.
    if let Some(last) = scan.blocks.last() {
        let start = usize::try_from(last.location.record_offset_bytes)?;
        if is_unfinished(bytes.get(start..).unwrap_or_default()) {
            scan.blocks.pop();
            (sound_bytes, rest) = (start, Rest::HalfAPage);
        }
    }
    let may_be_ours = rest == Rest::HalfAPage && bytes.len() <= LARGEST_PAGE_BYTES;
    if scan.blocks.is_empty() && !bytes.is_empty() && !may_be_ours {
        return Err(
            format!("{}: this is not a register, and stays as it is", path.display()).into()
        );
    }
    let (mut pages, mut last_seal) = (Vec::new(), BlockHash::default());
    for (number, place) in (1..).zip(&scan.blocks) {
        if place.previous_block_hash != last_seal {
            return Err(
                format!("page {number} of the register does not follow the last one").into()
            );
        }
        let changed = || format!("page {number} of the register was changed");
        let page = page_at(bytes, place).ok_or_else(changed)?;
        last_seal = page.seal;
        pages.push(page);
    }
    Ok(Reading { pages, sound_bytes, rest })
}

/// Nothing when the content of the page is not what its header says of it.
fn page_at(bytes: &[u8], place: &IndexedBlock) -> Option<Page> {
    let start = usize::try_from(place.location.block_offset_bytes()).ok()?;
    let page = bytes.get(start..)?.get(..usize::try_from(place.location.block_size_bytes).ok()?)?;
    let (header, body) = page.split_at_checked(HEADER_BYTES)?;
    let header = BlockHeader::decode_exact(header).ok()?;
    let (content_hash, file) = body.split_first_chunk()?;
    let file = str::from_utf8(file).ok()?.to_owned();
    let entry = Entry { file, content_hash: *content_hash };
    let is_whole = header.merkle_root == root_of(body);
    is_whole.then(|| Page { time: header.time, entry, seal: header.block_hash() })
}

/// Whether the power failed while this page was written, the last one: it stops short, or holds zeros in its mark or in the name of its
/// file, which have none. Nobody received its seal.
fn is_unfinished(rest: &[u8]) -> bool {
    if has_a_page_after(rest) || !starts_with_our_mark(rest) {
        return false;
    }
    let Some((mark, sized)) = rest.split_first_chunk::<MARK_BYTES>() else { return true };
    let Some((size, page)) = sized.split_first_chunk() else { return true };
    let Some(page) = page.get(..u32::from_le_bytes(*size) as usize) else { return true };
    let name = page.get(HEADER_BYTES + HASH_BYTES..).unwrap_or_default();
    mark.contains(&0) || name.is_empty() || name.contains(&0)
}

/// As far as it was written: the disk may have left zeros in its place.
fn starts_with_our_mark(rest: &[u8]) -> bool {
    rest.iter().zip(OUR_PAGES.as_bytes()).all(|(byte, ours)| byte == ours || *byte == 0)
}

/// Whether these bytes were never a page: they have neither its mark nor its version. With one of the two, a page was changed.
fn is_from_elsewhere(rest: &[u8]) -> bool {
    let version = rest.get(RECORD_HEADER_SIZE_BYTES..).unwrap_or_default();
    !starts_with_our_mark(rest)
        && !version.starts_with(&PAGE_VERSION.to_le_bytes())
        && !has_a_page_after(rest)
}

/// Whether another page starts in there: then nothing was cut, and the size that the first one gives is false. The four letters of the
/// mark may be in the name of a file, and never with a version four bytes after them.
fn has_a_page_after(rest: &[u8]) -> bool {
    let version = PAGE_VERSION.to_le_bytes();
    let mut starts = rest.windows(RECORD_HEADER_SIZE_BYTES + version.len()).skip(1);
    starts.any(|start| start.starts_with(OUR_PAGES.as_bytes()) && start.ends_with(&version))
}

/// A file of ours, whole. Nothing when it is not there yet.
fn read_ours(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(bytes),
        // Everybody knows its name: somebody may put a link there, and we would put pages in a file of their choice.
        Ok(there) if there.is_symlink() => {
            return Err(io::Error::other("a link is in the place of this file"));
        }
        _ => {}
    }
    open_file(path)?.read_to_end(&mut bytes)?;
    OpenOptions::new().append(true).open(path)?; // a register that is only for reading is not replaced either
    Ok(bytes)
}

/// Nothing leaves a register without a copy, not even half a page. Gives the name of this copy.
fn keep_apart(bytes: &[u8], start: usize, register: &Path) -> io::Result<PathBuf> {
    let name = with_ending(register, &format!("{PUT_APART}{start}"));
    let mut path = name.clone();
    // It may be cut twice at the same page: the first copy stays, and so does what somebody else put there.
    for number in 2_u32.. {
        match File::create_new(&path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                path = with_ending(&name, &format!(".{number}"));
            }
            copy => {
                let mut copy = copy?;
                copy.write_all(bytes)?;
                copy.sync_all()?; // before these bytes leave the register
                return Ok(path);
            }
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// The hash that the header holds: a page cannot change without its seal, nor without those after it.
fn root_of(body: &[u8]) -> MerkleRoot {
    MerkleRoot::from_hash(Hash256::from_bytes(Sha256::digest(body)))
}

/// Reads a little of the file at a time: it may be larger than the memory.
fn hash_of(file: &Path) -> io::Result<[u8; HASH_BYTES]> {
    let (mut file, mut hasher) = (open_file(file)?, Sha256::new());
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let count = file.read(&mut piece)?;
        if count == 0 {
            return Ok(hasher.finalize());
        }
        hasher.update(piece.get(..count).unwrap_or_default());
    }
}

/// Whether `file` is this one of ours. `REGISTER` may be `register`, on Windows and on macOS.
/// Half a page, that `open` moved beside the register: it is no photo of the day.
fn was_put_apart_from(file: &Path, register: &Path) -> bool {
    let start = with_ending(register, PUT_APART);
    let starts_alike = file
        .file_name()
        .zip(start.file_name())
        .is_some_and(|(name, start)| name.as_encoded_bytes().starts_with(start.as_encoded_bytes()));
    starts_alike && folder_of(file).ok() == folder_of(register).ok()
}

fn is_the_same(file: &Path, ours: &Path) -> bool {
    let small = |path: &Path| path.file_name().map(|name| name.to_string_lossy().to_lowercase());
    // In this order: to follow a name to its end takes the system longer than to read a small file.
    small(file) == small(ours) && leads_to(file, ours)
}

fn leads_to(file: &Path, ours: &Path) -> bool {
    fs::canonicalize(file).is_ok_and(|whole| whole == ours)
}

/// The folder that holds this file, by its whole name. The file need not be there yet.
fn folder_of(file: &Path) -> io::Result<PathBuf> {
    let folder = file.parent().filter(|folder| !folder.as_os_str().is_empty());
    fs::canonicalize(folder.unwrap_or(Path::new(".")))
}
