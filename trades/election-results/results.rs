//! The results of an election: each polling station signs its counts, and a register holds one page for each station, with the seal of
//! the page before. Whoever has the register and the list of the public keys counts everything again.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

use bitcoin2050_block_files::{
    BlockFileNumber, BlockHash, FileEnd, IndexedBlock, NetworkMagic, ObfuscationKey, ScanErrorKind,
    encode_record, scan_file,
};
use bitcoin2050_compact_encoding::{StreamCursor, open_container, write_container, write_leb128};
use bitcoin2050_primitives::{BlockHeader, Hash256, MerkleRoot, Sha256, hex};
use bitcoin2050_shrincs::{
    FxmssStructure, SecretKey, Sha256Engine, TreeShape, generate_keys, sign_stateless, verify, wipe,
};

use crate::counted::counted;
use crate::new_file::{Held, NewFile, hold, refuse_if_others_read, with_ending};

/// The first byte of what a station signs: change it when the format does.
const COUNTS_VERSION: u8 = 1;
/// The first byte of a declaration, which is the counts and their signature.
const DECLARATION_VERSION: u8 = 2;
/// What the pages start with, so that nothing takes them for blocks of Bitcoin.
const RESULT_PAGES: NetworkMagic = NetworkMagic::from_bytes(*b"VOTE");
const HEADER_BYTES: usize = 80;
const PAGE_VERSION: i32 = 1;
/// The register has no miners: each page weighs the same.
const LEAST_WORK_BITS: u32 = 0x207f_ffff;
/// Signed with each declaration, before the name of the election: the count of another election, or anything else that these keys sign,
/// is never taken for one of this election.
const PURPOSE: &str = "results of a polling station v1: ";
/// What the signature takes for its context, at most.
const MOST_CONTEXT_BYTES: usize = 255;
/// Far above any ballot paper: a longer list is a mistake, or an attack.
const MOST_CHOICES: usize = 1_000;
/// A thousand counts and their signature fit in it, and a file of a gigabyte does not.
pub const MOST_DECLARATION_BYTES: u64 = 1 << 15;
pub const SECRET_KEY_BYTES: usize = 82;
pub const PUBLIC_KEY_BYTES: usize = 48;
const SEED_BYTES: usize = 48;
/// The deepest tree that the keys allow. It matters for short signatures alone, and a station signs without a state.
const KEY_DEPTH: u8 = 255;

/// The public key of each station, by its number. It has no secret: everybody has this list.
pub type Stations = BTreeMap<u32, [u8; PUBLIC_KEY_BYTES]>;

/// What a polling station counted when it closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub station: u32,
    /// How many people may vote there.
    pub registered: u64,
    /// The ballots of each choice, in the order of the ballot paper: blank and spoiled ones have their place in it too.
    pub counts: Vec<u64>,
}

impl Declaration {
    /// The ballots found in the box. `None` when they pass 64 bits, which no election does.
    pub fn voters(&self) -> Option<u64> {
        self.counts.iter().try_fold(0_u64, |sum, count| sum.checked_add(*count))
    }

    /// Two streams of small numbers: who speaks, then the counts. A station of 800 voters and twelve choices takes some 25 bytes.
    pub fn encode(&self) -> Vec<u8> {
        let (mut who, mut counts) = (Vec::new(), Vec::new());
        write_leb128(&mut who, u64::from(self.station));
        write_leb128(&mut who, self.registered);
        write_leb128(&mut counts, self.counts.len() as u64);
        for count in &self.counts {
            write_leb128(&mut counts, *count);
        }
        write_container(COUNTS_VERSION, &[&who, &counts])
    }

    /// Reads what `encode` wrote, from bytes that nobody trusts yet: a length that lies takes no memory.
    pub fn decode(bytes: &[u8]) -> Result<Self, Box<dyn Error>> {
        let [who, counts] = open_container(bytes, COUNTS_VERSION)?;
        let mut who = StreamCursor::new("station", who);
        let mut counts = StreamCursor::new("counts", counts);
        let station = who.read_leb128_u32()?;
        let registered = who.read_leb128()?;
        who.expect_end()?;
        let choice_count = counts.read_count()?;
        if choice_count > MOST_CHOICES {
            return Err(format!("{choice_count} choices: {MOST_CHOICES} at most").into());
        }
        let mut read = Vec::with_capacity(choice_count);
        for _ in 0..choice_count {
            read.push(counts.read_leb128()?);
        }
        counts.expect_end()?;
        Ok(Self { station, registered, counts: read })
    }

    /// A box never holds more ballots than the station has voters, and a ballot paper has one choice at least.
    pub fn check(&self) -> Result<(), String> {
        let station = self.station;
        if self.counts.is_empty() {
            return Err(format!("station {station} counts no choice"));
        }
        let voters =
            self.voters().ok_or_else(|| format!("station {station}: the ballots pass 64 bits"))?;
        if voters > self.registered {
            let registered = self.registered;
            let ballots = counted(voters, "ballot");
            let registered = counted(registered, "registered voter");
            return Err(format!("station {station} counts {ballots} for {registered}"));
        }
        Ok(())
    }
}

/// What the signature of a station is bound to: this kind of text, and this election.
fn context_of(election: &str) -> Result<Vec<u8>, String> {
    let context = [PURPOSE, election].concat().into_bytes();
    if election.is_empty() || context.len() > MOST_CONTEXT_BYTES {
        let most = MOST_CONTEXT_BYTES - PURPOSE.len();
        return Err(format!("the name of an election has from 1 to {most} bytes"));
    }
    Ok(context)
}

fn key_structure() -> Result<FxmssStructure, Box<dyn Error>> {
    Ok(FxmssStructure::new(TreeShape::Unbalanced, KEY_DEPTH)?)
}

/// Makes the key of a station, in a file that only its owner reads, and never over another key. It gives the public key, for the list.
pub fn make_station_key(secret: &Path) -> Result<[u8; PUBLIC_KEY_BYTES], Box<dyn Error>> {
    let mut seed = [0; SEED_BYTES];
    getrandom::fill(&mut seed)?;
    let key = generate_keys(&seed, key_structure()?);
    wipe(&mut seed);

    let mut bytes = [0; SECRET_KEY_BYTES];
    key.write_to(&mut bytes);
    let written = NewFile::create_private(secret).and_then(|mut file| {
        file.write_all(&bytes)?;
        file.keep()
    });
    wipe(&mut bytes);
    written?;
    Ok(key.public_key().to_bytes())
}

/// Reads the key of a station, and checks it: a disk that lost a bit would make another key of it, that no list knows.
pub fn read_station_key(secret: &Path) -> Result<SecretKey, Box<dyn Error>> {
    let mut bytes = fs::read(secret).map_err(|error| named(secret, &error))?;
    let key = SecretKey::from_bytes(&bytes);
    wipe(&mut bytes);
    let key = key.map_err(|error| named(secret, &error))?;
    if !key.is_consistent_with(key_structure()?, Sha256Engine::fastest()) {
        return Err(named(secret, &"this key is damaged, or it is not that of a station").into());
    }
    refuse_if_others_read(secret, "key")?;
    Ok(key)
}

/// One station a line: its number, a space, and the 96 digits of its public key.
pub fn line_of(station: u32, public_key: &[u8; PUBLIC_KEY_BYTES]) -> String {
    format!("{station} {}\n", hex::encode(public_key))
}

/// Reads the list of the stations. A station that is there twice is refused: which of its keys counts?
pub fn read_stations(list: &Path) -> Result<Stations, Box<dyn Error>> {
    let text = fs::read_to_string(list).map_err(|error| named(list, &error))?;
    let mut stations = Stations::new();
    for (number, line) in (1..).zip(text.lines()) {
        let wrong = || {
            named(
                list,
                &format!(
                    "line {number} is not the number of a station, then the 96 digits of its key"
                ),
            )
        };
        let (station, digits) = line.split_once(' ').ok_or_else(wrong)?;
        let station: u32 = station.parse().map_err(|_| wrong())?;
        let public_key = key_of_digits(digits).ok_or_else(wrong)?;
        if stations.insert(station, public_key).is_some() {
            return Err(
                named(list, &format!("line {number}: station {station} is there twice")).into()
            );
        }
    }
    if stations.is_empty() {
        return Err(named(list, &"no station is in this list").into());
    }
    Ok(stations)
}

fn key_of_digits(digits: &str) -> Option<[u8; PUBLIC_KEY_BYTES]> {
    hex::decode(digits).ok()?.try_into().ok()
}

/// What a station sends, and what its page holds: the counts as it wrote them, then its signature of them for this election. Counts that
/// cannot be are refused here, so that the station hears of it before anybody else.
pub fn sign_declaration(
    key: &SecretKey,
    election: &str,
    declaration: &Declaration,
) -> Result<Vec<u8>, Box<dyn Error>> {
    declaration.check()?;
    sign_as_it_is(key, election, declaration)
}

/// The same without a look at the counts: a station that is wrong, or that lies, signs what it likes. Whoever reads checks again.
pub fn sign_as_it_is(
    key: &SecretKey,
    election: &str,
    declaration: &Declaration,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let counts = declaration.encode();
    let signature = sign_stateless(&counts, &context_of(election)?, key, None)?;
    Ok(write_container(DECLARATION_VERSION, &[&counts, signature.as_bytes()]))
}

/// Believes a declaration only once its signature is that of the station that it names, for this election, and its counts are possible.
pub fn read_declaration(
    signed: &[u8],
    stations: &Stations,
    election: &str,
) -> Result<Declaration, Box<dyn Error>> {
    let [counts, signature] = open_container(signed, DECLARATION_VERSION)?;
    let declaration = Declaration::decode(counts)?;
    let station = declaration.station;
    let public_key =
        stations.get(&station).ok_or_else(|| format!("station {station} is not in the list"))?;
    verify(counts, signature, &context_of(election)?, public_key).map_err(|error| {
        format!(
            "this is not what station {station} signed for this election: {}",
            error.explanation()
        )
    })?;
    declaration.check()?;
    Ok(declaration)
}

/// Reads the file of a declaration. A stranger may give a file of any size: what a declaration cannot take is not read.
pub fn read_declaration_file(path: &Path) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|error| named(path, &error))?;
    let mut signed = Vec::new();
    let read = file.take(MOST_DECLARATION_BYTES + 1).read_to_end(&mut signed);
    read.map_err(|error| named(path, &error))?;
    if signed.len() as u64 > MOST_DECLARATION_BYTES {
        return Err(named(
            path,
            &format!("a declaration has {MOST_DECLARATION_BYTES} bytes at most"),
        ));
    }
    Ok(signed)
}

/// What all the stations of a register counted together.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Totals {
    pub stations: u64,
    pub registered: u64,
    pub voters: u64,
    pub counts: Vec<u64>,
}

impl Totals {
    /// Every station has the same ballot paper: one that counts another number of choices is refused, and changes nothing.
    fn add(&mut self, declaration: &Declaration) -> Result<(), String> {
        let (station, choices) = (declaration.station, declaration.counts.len());
        if self.stations > 0 && self.counts.len() != choices {
            let others = self.counts.len();
            let choices = counted(choices, "choice");
            return Err(format!("station {station} counts {choices}, and the others {others}"));
        }
        let too_large = || format!("with station {station}, a total passes 64 bits");
        let voters = declaration.voters().ok_or_else(too_large)?;
        let mut counts = self.counts.clone();
        counts.resize(choices, 0);
        for (total, count) in counts.iter_mut().zip(&declaration.counts) {
            *total = total.checked_add(*count).ok_or_else(too_large)?;
        }
        let registered =
            self.registered.checked_add(declaration.registered).ok_or_else(too_large)?;
        self.voters = self.voters.checked_add(voters).ok_or_else(too_large)?;
        (self.registered, self.counts, self.stations) = (registered, counts, self.stations + 1);
        Ok(())
    }
}

/// A page of the register, once it was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The hash of this page, which holds the seal of the one before.
    pub seal: BlockHash,
    /// When it was added, in seconds since 1970, as the computer of the register had it.
    pub time: u32,
    pub declaration: Declaration,
}

/// A register that was read whole, and checked: its seals, each signature, each count.
pub struct Register {
    bytes: Vec<u8>,
    pub pages: Vec<Page>,
    pub totals: Totals,
    /// The seal of the last page: it answers for all of them. Sixty-four zeros for a register without a page.
    pub last_seal: BlockHash,
    stations_with_a_page: BTreeSet<u32>,
    /// Nobody else adds a page while we do.
    lock: Option<Held>,
}

impl Register {
    /// Reads a register to count it again. One that is not there yet has no page.
    pub fn open(path: &Path, stations: &Stations, election: &str) -> Result<Self, Box<dyn Error>> {
        let bytes = match fs::read(path) {
            // `keep` writes no register without a page: a full disk, or a copy that failed, has emptied this one.
            Ok(bytes) if bytes.is_empty() => {
                let why = "it is empty, and a register has one page at least: bring it back from a copy, or remove it to begin a new one";
                return Err(named(path, &why).into());
            }
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(named(path, &error).into()),
        };
        let mut register = Self {
            bytes: Vec::new(),
            pages: Vec::new(),
            totals: Totals::default(),
            last_seal: BlockHash::default(),
            stations_with_a_page: BTreeSet::new(),
            lock: None,
        };
        for (number, place) in (1..).zip(&whole_pages(&bytes, path)?) {
            let page = register.check_page(&bytes, place, stations, election);
            let page = page.map_err(|error| named(path, &format!("page {number}: {error}")))?;
            register.take(page).map_err(|error| named(path, &format!("page {number}: {error}")))?;
        }
        register.bytes = bytes;
        Ok(register)
    }

    /// The same, to add pages: a second program that adds at the same time is refused, and loses nothing of what this one writes.
    pub fn open_to_add(
        path: &Path,
        stations: &Stations,
        election: &str,
    ) -> Result<Self, Box<dyn Error>> {
        let lock = hold(&with_ending(path, ".lock")).map_err(|error| match error.kind() {
            ErrorKind::WouldBlock => named(path, &"another program holds it"),
            _ => error.to_string(),
        })?;
        let mut register = Self::open(path, stations, election)?;
        register.lock = Some(lock);
        Ok(register)
    }

    /// One page of the file: it holds the seal before, its own fingerprint, and a declaration that its station signed.
    fn check_page(
        &self,
        bytes: &[u8],
        place: &IndexedBlock,
        stations: &Stations,
        election: &str,
    ) -> Result<Page, Box<dyn Error>> {
        let start = usize::try_from(place.location.block_offset_bytes())?;
        let size = usize::try_from(place.location.block_size_bytes)?;
        let record =
            bytes.get(start..start.saturating_add(size)).ok_or("it ends after the file")?;
        let (header, signed) = record.split_at_checked(HEADER_BYTES).ok_or("it has no header")?;
        let header = BlockHeader::decode_exact(header)?;
        if header.previous_block_hash != self.last_seal {
            return Err("it does not hold the seal of the page before".into());
        }
        let is_ours =
            header.version == PAGE_VERSION && header.bits == LEAST_WORK_BITS && header.nonce == 0;
        if !is_ours || header.merkle_root != fingerprint_of(signed) {
            return Err("it was changed".into());
        }
        let declaration = read_declaration(signed, stations, election)?;
        Ok(Page { seal: place.block_hash, time: header.time, declaration })
    }

    /// A station has one page: a second one, even with the same counts, would be counted twice.
    fn take(&mut self, page: Page) -> Result<(), String> {
        let station = page.declaration.station;
        if self.stations_with_a_page.contains(&station) {
            return Err(format!("station {station} has a page already"));
        }
        self.totals.add(&page.declaration)?;
        self.stations_with_a_page.insert(station);
        self.last_seal = page.seal;
        self.pages.push(page);
        Ok(())
    }

    /// Adds the page of a station, once its declaration is believed. Nothing is on the disk before `keep`. `now` is in seconds since 1970.
    pub fn add(
        &mut self,
        signed: &[u8],
        stations: &Stations,
        election: &str,
        now: u32,
    ) -> Result<&Page, Box<dyn Error>> {
        let declaration = read_declaration(signed, stations, election)?;
        let header = BlockHeader {
            version: PAGE_VERSION,
            previous_block_hash: self.last_seal,
            merkle_root: fingerprint_of(signed),
            time: now,
            bits: LEAST_WORK_BITS,
            nonce: 0,
        };
        let record = encode_record(RESULT_PAGES, &[&header.encode(), signed].concat())?;
        self.take(Page { seal: header.block_hash(), time: now, declaration })?;
        self.bytes.extend(record);
        self.pages.last().ok_or_else(|| "the page that was just added is gone".into())
    }

    /// Writes the register down to the disk, whole, under another name, then gives it its own: after a power cut it has the pages of
    /// before, or the new ones too.
    pub fn keep(&self, path: &Path) -> Result<(), String> {
        if self.lock.is_none() {
            return Err(named(path, &"this register was opened to be read: open it to add"));
        }
        if self.pages.is_empty() {
            return Ok(());
        }
        let written = NewFile::in_place_of(path).and_then(|mut file| {
            file.write_all(&self.bytes)?;
            file.replace()
        });
        written.map_err(|error| error.to_string())
    }

    /// How many pages a seal answers for: the one that has it, and all those before. `None` when no page has it: the register was written
    /// again, or it is another one.
    pub fn pages_under(&self, seal: &BlockHash) -> Option<usize> {
        self.pages.iter().position(|page| page.seal == *seal).map(|place| place + 1)
    }
}

/// The places of the pages of a register. Only a file that ends with its last page is one: a register that was cut says less than it did.
fn whole_pages(bytes: &[u8], path: &Path) -> Result<Vec<IndexedBlock>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let scan = scan_file(bytes, BlockFileNumber(0), ObfuscationKey::NONE, RESULT_PAGES);
    let after = scan.blocks.len() + 1;
    match scan.end {
        FileEnd::Complete => Ok(scan.blocks),
        FileEnd::PreallocatedTail { offset_bytes } | FileEnd::Leftover { offset_bytes } => {
            Err(named(
                path,
                &format!(
                    "from byte {offset_bytes} on, where page {after} would start, this is no page: the register was cut, or changed"
                ),
            ))
        }
        FileEnd::Damaged(error) => {
            let (place, why) = (error.offset_bytes, in_words(&error.kind));
            Err(named(path, &format!("page {after}, at byte {place}, is cut or changed: {why}")))
        }
    }
}

/// For a town hall, and not for a programmer.
fn in_words(damage: &ScanErrorKind) -> String {
    match damage {
        ScanErrorKind::TruncatedRecord { needed_bytes, available_bytes } => {
            format!("it has {needed_bytes} bytes, and {available_bytes} are left")
        }
        ScanErrorKind::ChangedHeader => "its first bytes are not those that were sealed".to_owned(),
        ScanErrorKind::Unreadable { reason } => format!("the disk does not give it, {reason}"),
        _ => "no page begins there as one must".to_owned(),
    }
}

/// The SHA-256 of what a page holds, kept in its header: the seal of the page covers it.
fn fingerprint_of(signed: &[u8]) -> MerkleRoot {
    MerkleRoot::from_hash(Hash256::from_bytes(Sha256::digest(signed)))
}

/// An error says which file it is about.
pub fn named(path: &Path, error: &dyn std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}
