//! A catalogue of millions of parts in a folder, made in one go from a CSV file in order. Each part is then found in less than a
//! millisecond.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, ErrorKind, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_utxo_store::{
    BlockTag, BulkLoad, Coin, EngineError, OutPoint, PageStore, PageStoreOptions, ScriptTable,
};

use crate::held_file;

/// A reference is its own key, and a key has 32 bytes. This way the order of the file is that of the folder.
const LONGEST_REFERENCE_BYTES: usize = 32;
/// Before each name. In Bitcoin, a text that starts with the letter `j` can never be used, and the crate leaves it out.
const MARK: u8 = 0;
const LONGEST_NAME_BYTES: usize = 9_999;
/// What the crate takes.
const MOST_CENTS: u64 = 2_100_000_000_000_000;
/// Excel writes it at the start of a file, and nobody sees it.
const FILE_MARK: char = '\u{feff}';
/// One program at a time has a catalogue open: the next one waits that long for its turn.
const PATIENCE: Duration = Duration::from_secs(10);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(5);
/// What the crate calls the age of an entry. With 0, each goes to the disk at once, and the memory stays small.
const OLD: u32 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub reference: String,
    pub cents: u64,
    pub name: String,
}

/// A file with the number of parts, beside those of the crate: while a program reads the catalogue, no other one opens it to count.
const COUNT: &str = "count.txt";
/// The file of the crate that says which others belong to a catalogue.
const MANIFEST: &str = "MANIFEST";
/// Beside the catalogues: who writes in it has the turn of a load.
const LOCK: &str = "LOCK";
/// After the number of a catalogue that is not whole yet.
const UNFINISHED: &str = ".unfinished";

/// What to do with a list that lost more than a tenth of its parts. Most often, the file came cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmallerList {
    Refused,
    Taken,
}

/// Makes the catalogue again from the lines `reference,cents,name`, in the order of their bytes: `LC_ALL=C sort -t, -k1,1` gives it. The one
/// before stays in place until the last line is in: a wrong line, a file that came cut or a full disk changes nothing. Gives the number of
/// parts.
pub fn load(
    lines: impl BufRead,
    folder: &Path,
    smaller_list: SmallerList,
) -> Result<usize, Box<dyn Error>> {
    refuse_other_files(folder)?;
    let _alone = take_turn(folder)?; // until the end of this load
    let numbers = finished_loads(folder)?;
    // A damaged catalogue asks for the file again: then there is nothing to compare it with.
    let before = match numbers.last() {
        Some(last) => count_in(&folder.join(last.to_string()))?.unwrap_or(0),
        None => 0,
    };
    let mut next = numbers.last().map_or(1, |last| last + 1);
    while folder.join(next.to_string()).exists() {
        next += 1; // a folder of yours has this name
    }

    // `7.unfinished` while it is loaded, `7` once it is whole. What a load left when it was killed is replaced.
    let unfinished = folder.join(format!("{next}{UNFINISHED}"));
    remove_if_there(&unfinished).map_err(named(&unfinished))?;
    let made = make(lines, &unfinished).and_then(|count| {
        match why_not_taken(count, before, smaller_list) {
            Some(reason) => Err(reason.into()),
            None => Ok(count),
        }
    });
    let count = made.inspect_err(|_| {
        remove_if_there(&unfinished).ok(); // for its room: the next load would remove it too
    })?;
    let whole = folder.join(next.to_string());
    held_file::rename(&unfinished, &whole).map_err(named(&unfinished))?;
    sync_folder_of(&whole).map_err(named(folder))?;

    // The one before stays, for the programs that still read it.
    for old in numbers.iter().rev().skip(1) {
        // Windows keeps an older one that somebody still reads: the next load removes it.
        remove_if_there(&folder.join(old.to_string())).ok();
    }
    Ok(count)
}

/// The first load makes nothing beside the files of somebody else: it may be the wrong folder.
fn refuse_other_files(folder: &Path) -> Result<(), Box<dyn Error>> {
    let names = names_in(folder)?;
    let is_ours = |name: &String| {
        name.parse().is_ok_and(|number: u32| is_catalogue(&folder.join(number.to_string())))
    };
    // Some systems leave a hidden file wherever somebody looks, and a load that was killed leaves its own folder.
    let is_nothing =
        |name: &String| name == LOCK || name.starts_with('.') || name.ends_with(UNFINISHED);
    if names.iter().any(is_ours) || names.iter().all(is_nothing) {
        return Ok(());
    }
    Err("there are other files in this folder: give a new one, or an empty one".into())
}

/// The turn of a load, until it is dropped.
pub struct Turn(File);

impl Drop for Turn {
    fn drop(&mut self) {
        // Closing is not enough: a program that another thread is starting has a copy of the file for an instant.
        self.0.unlock().ok();
    }
}

/// One load at a time: two would write in the same folder.
pub fn take_turn(folder: &Path) -> Result<Turn, Box<dyn Error>> {
    let file = folder.join(LOCK);
    fs::create_dir_all(folder).and_then(|()| sync_folder_of(folder)).map_err(named(folder))?;
    let lock = open_ours(&file, OpenOptions::new().write(true));
    let lock = lock.map_err(named(&file))?;
    match lock.try_lock() {
        Ok(()) => Ok(Turn(lock)),
        Err(TryLockError::WouldBlock) => Err("another load is at work".into()),
        Err(TryLockError::Error(error)) => Err(named(&file)(error).into()),
    }
}

/// Opens a file of ours, or makes it. Everybody knows its name: somebody may put a link there, and we would write in a file of their choice.
fn open_ours(path: &Path, options: &OpenOptions) -> io::Result<File> {
    match options.clone().create_new(true).open(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if path.is_symlink() {
                return Err(io::Error::other("a link is in the place of this file"));
            }
            options.open(path)
        }
        new => new,
    }
}

/// All the lines in a new folder, on the disk for good. Gives their number.
fn make(lines: impl BufRead, folder: &Path) -> Result<usize, Box<dyn Error>> {
    let start = BlockTag { height: OLD, block_hash: [0; 32] };
    let mut new = BulkLoad::create(folder, ScriptTable::new(), start, PageStoreOptions::default())?;
    for (number, line) in (1..).zip(lines.lines()) {
        let at_line = |reason: &dyn std::fmt::Display| format!("line {number}: {reason}");
        let line = line.map_err(|error| at_line(&error))?;
        let line = if number == 1 { line.trim_start_matches(FILE_MARK) } else { &line };
        let part = part_of(line).map_err(|reason| at_line(&reason))?;
        let key = key_of(&part.reference).ok_or_else(|| at_line(&"this reference is too long"))?;
        new.push(key, entry_of(&part)).map_err(|error| match error {
            EngineError::KeysOutOfOrder { previous, next } if previous == next => {
                at_line(&format!("{} is there twice", part.reference))
            }
            EngineError::KeysOutOfOrder { .. } => {
                at_line(&"sort the file first, with LC_ALL=C sort -t, -k1,1")
            }
            disk => disk.to_string(), // this line has no part in it
        })?;
    }
    let (catalogue, _) = new.finish()?;
    let count = catalogue.coin_count();
    drop(catalogue); // so that the folder can take its name on every system
    write_count(&folder.join(COUNT), count).map_err(named(folder))?;
    Ok(count)
}

/// Says which file the system speaks of.
fn named(path: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |error| format!("{}: {error}", path.display())
}

fn remove_if_there(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        outcome => outcome,
    }
}

fn why_not_taken(count: usize, before: usize, smaller_list: SmallerList) -> Option<String> {
    if count == 0 {
        return Some("there is no part in it".to_owned());
    }
    let is_cut = count < before - before / 10;
    (is_cut && smaller_list == SmallerList::Refused).then(|| {
        let parts = if count == 1 { "part" } else { "parts" };
        format!("{count} {parts} only, and the list before has {before}. Is the file whole? If it is, add --smaller")
    })
}

fn write_count(path: &Path, count: usize) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(count.to_string().as_bytes())?;
    file.sync_all()?;
    sync_folder_of(path)
}

/// `None` when it is gone or damaged: then nobody knows what is missing.
fn count_in(catalogue: &Path) -> Result<Option<usize>, String> {
    let file = catalogue.join(COUNT);
    match fs::read_to_string(&file) {
        Ok(text) => Ok(text.parse().ok()),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::InvalidData) => {
            Ok(None)
        }
        Err(error) => Err(named(&file)(error)),
    }
}

/// The name of a file or of a folder is in the folder around it: without this, a cut of power right after may take it back. Windows does it
/// by itself.
fn sync_folder_of(path: &Path) -> io::Result<()> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    if cfg!(unix) { File::open(folder.unwrap_or(Path::new(".")))?.sync_all() } else { Ok(()) }
}

/// Open it once when your program starts, and again after a load. Behind a `Mutex`, all its threads may ask: a search takes a few microseconds.
pub struct Catalogue {
    parts: PageStore,
}

impl Catalogue {
    /// The last one that was loaded whole. While another program has it, waits for its turn.
    pub fn open(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let numbers = finished_loads(folder)?;
            let last = numbers.last().ok_or("no catalogue was loaded in this folder")?;
            let whole = folder.join(last.to_string());
            let parts = match PageStore::open(&whole, PageStoreOptions::default()) {
                Err(EngineError::DirectoryLocked { .. }) if Instant::now() < deadline => {
                    thread::sleep(TIME_BETWEEN_TRIES);
                    continue;
                }
                opened => opened.map_err(|error| why_not_open(&error))?.0,
            };
            if count_in(&whole)? != Some(parts.coin_count()) {
                return Err("parts are missing in it. Load the file again".into());
            }
            return Ok(Self { parts });
        }
    }

    pub fn find(&self, reference: &str) -> Result<Option<Part>, Box<dyn Error>> {
        let Some(key) = key_of(reference.trim()) else { return Ok(None) };
        Ok(self.parts.coin(&key)?.map(|entry| part_in(&key, &entry)))
    }

    /// Every part, in the order of the file.
    pub fn each(&self, mut see: impl FnMut(Part)) -> Result<(), Box<dyn Error>> {
        self.parts.for_each_coin_in_key_order(|key, entry| {
            see(part_in(key, entry));
            Ok(())
        })?;
        Ok(())
    }
}

fn why_not_open(error: &EngineError) -> String {
    match error {
        EngineError::DirectoryLocked { .. } => {
            "another program is reading it, and keeps it open".to_owned()
        }
        // A full disk, a right that is missing: the files are whole. This folder held parts: empty, it has lost them.
        error if !error.is_damage() && !matches!(error, EngineError::NoManifest { .. }) => {
            error.to_string()
        }
        damage => format!("a file is damaged or missing ({damage}). Load the file again"),
    }
}

/// The numbers of the catalogues that are whole, the last one at the end.
fn finished_loads(folder: &Path) -> Result<Vec<u32>, Box<dyn Error>> {
    let names = names_in(folder)?;
    let numbers = names.iter().filter_map(|name| name.parse::<u32>().ok());
    let mut numbers: Vec<u32> =
        numbers.filter(|number| is_catalogue(&folder.join(number.to_string()))).collect();
    numbers.sort_unstable();
    Ok(numbers)
}

/// A number is not enough: `2023` may be a folder of yours, and old catalogues are removed. One of ours has at least one of these files, even
/// when the disk has lost the other.
fn is_catalogue(folder: &Path) -> bool {
    [COUNT, MANIFEST].iter().any(|file| folder.join(file).exists())
}

/// None when the folder is not there yet.
fn names_in(folder: &Path) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned())).collect()
}

/// The name is the end of the line, commas included.
fn part_of(line: &str) -> Result<Part, &'static str> {
    let (reference, rest) = line.split_once(',').ok_or("not like `A-1207,1999,Oil filter`")?;
    let (cents, name) = rest.split_once(',').ok_or("not like `A-1207,1999,Oil filter`")?;
    if reference.is_empty() {
        return Err("the reference is missing");
    }
    if reference.starts_with(FILE_MARK) {
        return Err(
            "Excel put a mark that nobody sees at the start of the file: take it away before you sort, with tail -c +4",
        );
    }
    if reference.contains(char::is_control) {
        return Err("there is a character in the reference that nobody sees");
    }
    if reference.starts_with('"') {
        return Err("take the quotation marks out of the file first, with tr -d '\"'");
    }
    if reference.trim() != reference {
        return Err("there is a space before or after the reference: take it away");
    }
    let cents = cents.parse().map_err(|_| "the price is not a number of cents")?;
    if cents > MOST_CENTS {
        return Err("this price is too high");
    }
    if name.len() > LONGEST_NAME_BYTES {
        return Err("this name is too long");
    }
    Ok(Part { reference: reference.to_owned(), cents, name: name.to_owned() })
}

/// The bytes of the reference, then zeros. `None` when they do not fit, or end with a zero that would be taken for ours.
fn key_of(reference: &str) -> Option<OutPoint> {
    let bytes = reference.as_bytes();
    let mut txid = [0; LONGEST_REFERENCE_BYTES];
    txid.get_mut(..bytes.len())?.copy_from_slice(bytes);
    (!bytes.contains(&0)).then_some(OutPoint { txid, output_index: 0 })
}

fn entry_of(part: &Part) -> Coin {
    let script_pubkey = [&[MARK], part.name.as_bytes()].concat().into();
    Coin { height: OLD, is_coinbase: false, amount_sats: part.cents, script_pubkey }
}

fn part_in(key: &OutPoint, entry: &Coin) -> Part {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let length = key.txid.iter().position(|byte| *byte == 0).unwrap_or(LONGEST_REFERENCE_BYTES);
    Part {
        reference: text(&key.txid[..length]),
        cents: entry.amount_sats,
        name: text(entry.script_pubkey.get(1..).unwrap_or_default()),
    }
}
