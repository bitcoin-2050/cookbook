//! Keeps years of readings in a small file, where they are added a day or an hour at a time. A power cut costs nothing of what was
//! there, and a damage is found, passed over and told.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use bitcoin2050_compact_encoding::{
    StreamCursor, open_container, write_container, write_leb128, zigzag,
};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::blocks::{
    Parts, bytes_at, parts_after, put_aside, read_block, sync_folder_of, write_block,
};

/// The first bytes of the file. Another file given by mistake is left as it is.
const FILE_MARK: &[u8; 8] = b"readings";
/// The first byte of each block says what it holds. Change its number when that changes.
const OPENING: u8 = 5;
const READINGS: u8 = 4;
/// Where half a block goes, that an `add` left when it was cut.
const CUT: &str = "cut";
/// The same for its first block, that says what it was given: only you know what is missing, and it is told until you remove this file.
const LOST: &str = "lost";
const READINGS_PER_BLOCK: usize = 10_000;
/// What a block takes once open, at most: one that says more is damaged. The two limits below keep those of `add` well under it.
const MAX_BLOCK_BYTES: u64 = 16 << 20;
const LONGEST_NAME_BYTES: usize = 1_000;
const NAMES_IN_AN_OPENING: usize = 1_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub time_seconds: i64,
    pub sensor: String,
    /// `21.35` is 2135: whole numbers come back exactly.
    pub hundredths: i64,
}

/// What an `add` writes before its readings. If the power goes off, this alone tells for ever what is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub count: u64,
    pub first_seconds: i64,
    pub last_seconds: i64,
    /// The first thousand of them, in the order of the alphabet.
    pub sensors: BTreeSet<String>,
    pub other_sensors: u64,
}

/// What an `add` has done.
#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    /// Those that this `add` wrote, and not all those of the file.
    pub bytes: u64,
    /// Of what earlier ones were given.
    pub missing: Missing,
    /// Half a block that the last one left when it was cut: it is in this file now.
    pub aside: Option<PathBuf>,
}

/// What is not in the file, or cannot be read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Missing {
    /// The parts of the file that are damaged, or that were cut.
    pub holes: Vec<Range<u64>>,
    /// What was given to each `add` that was cut or damaged, until the same is added again and is whole.
    pub not_whole: Vec<Opening>,
    /// The files that hold all that is left of an `add` that was cut before it said what it was given.
    pub lost: Vec<PathBuf>,
}

impl Missing {
    /// What somebody has to hear, and `None` when everything is there.
    pub fn in_words(&self) -> Option<String> {
        if self.is_nothing() {
            return None;
        }
        let mut words = Vec::new();
        for hole in &self.holes {
            words.push(format!("bytes {} to {} cannot be read", hole.start, hole.end));
        }
        for opening in &self.not_whole {
            let Opening { count, first_seconds, last_seconds, sensors, other_sensors } = opening;
            let readings = if *count == 1 { "reading" } else { "readings" };
            words.push(format!(
                "an add was cut or damaged, add its CSV again: \
                 {count} {readings} from {first_seconds} to {last_seconds}, {}",
                names_in_words(sensors, *other_sensors)
            ));
        }
        for lost in &self.lost {
            let lost = lost.display();
            words.push(format!(
                "an add was cut before it said what it was given: add its CSV again, then remove {lost}"
            ));
        }
        Some(words.join("\n"))
    }

    pub fn is_nothing(&self) -> bool {
        *self == Self::default()
    }
}

/// Of those that an error gives: a file may hold a million.
const MOST_NAMES: usize = 10;

/// The first ones, and how many there are after them. `others` are not in `names`.
pub fn names_in_words(names: &BTreeSet<String>, others: u64) -> String {
    let shown: Vec<&str> = names.iter().take(MOST_NAMES).map(String::as_str).collect();
    let others = others + (names.len() - shown.len()) as u64;
    let shown = shown.join(", ");
    match others {
        0 => shown,
        1 => format!("{shown} and another one"),
        _ => format!("{shown} and {others} others"),
    }
}

/// Adds the readings at the end of the file. They are on the disk for good when it comes back.
pub fn add(path: &Path, readings: &[Reading]) -> Result<Added, Box<dyn Error>> {
    refuse_a_long_name(readings)?;
    let mut options = OpenOptions::new();
    // To write rather than to append: Windows would not let us cut what is damaged at the end.
    options.read(true).write(true);
    // One program adds at a time, and those that read wait for it.
    let turn = open_ours(&lock_of(path), &options)?;
    turn.lock()?;
    let mut file = open_ours(path, &options)?;
    let end = file.metadata()?.len();
    let (mut missing, mut aside) = (Missing::default(), None);
    let start = bytes_at(&mut file, 0..FILE_MARK.len() as u64)?;
    if start != FILE_MARK && FILE_MARK.starts_with(&start) {
        // A new file, or one whose very first bytes were cut.
        if !start.is_empty() {
            aside = Some(put_aside(&mut file, &(0..end), path, LOST)?);
        }
        file.rewind()?;
        file.write_all(FILE_MARK)?;
        sync_folder_of(path)?;
    } else {
        // A hole in the middle stays where it is, and what follows it too. At the end, it is an `add` that was cut.
        let is_last_whole;
        (missing, is_last_whole) = walk(&mut file, |_| ())?;
        if let Some(cut) = missing.holes.pop_if(|hole| hole.end == end) {
            let word = if is_last_whole { LOST } else { CUT };
            aside = Some(put_aside(&mut file, &cut, path, word)?);
        }
    }
    missing.lost = lost_beside(path)?;
    file.seek(SeekFrom::End(0))?;
    let mut bytes = 0;
    let opening = opening_of(readings);
    missing.not_whole.retain(|given| Some(given) != opening.as_ref()); // it comes again now
    let opening = opening.map(|opening| pack_opening(&opening));
    for block in opening.into_iter().chain(readings.chunks(READINGS_PER_BLOCK).map(pack)) {
        let packed = compress(&block, &EncoderOptions::new(CompressionLevel::DEFAULT));
        bytes += write_block(&mut file, &packed)?;
    }
    file.sync_all()?;
    Ok(Added { bytes, missing, aside })
}

/// Nothing of these readings is written: a block of such names could not be read again.
fn refuse_a_long_name(readings: &[Reading]) -> Result<(), String> {
    let mut names = readings.iter().map(|reading| &reading.sensor);
    let Some(name) = names.find(|name| name.len() > LONGEST_NAME_BYTES) else {
        return Ok(());
    };
    let (bytes, start) = (name.len(), name.chars().take(40).collect::<String>());
    Err(format!("a sensor has a name of {bytes} bytes, {LONGEST_NAME_BYTES} at most: {start}…"))
}

/// Calls `found` with each reading that can be read, and says what cannot.
pub fn read(path: &Path, found: impl FnMut(Reading)) -> Result<Missing, Box<dyn Error>> {
    let _turn = wait_for_those_who_add(path)?;
    let (mut missing, _) = walk(&mut File::open(path)?, found)?;
    missing.lost = lost_beside(path)?;
    Ok(missing)
}

/// Gives what is missing, and whether the last `add` is whole.
fn walk(
    file: &mut File,
    mut found: impl FnMut(Reading),
) -> Result<(Missing, bool), Box<dyn Error>> {
    let Parts { blocks, mut holes } = parts_in(file)?;
    // Each `add`, and how many of its readings are still to come.
    let mut adds: Vec<(Opening, u64)> = Vec::new();
    for block in blocks {
        match content_of(&read_block(file, &block)?) {
            Some(Content::Opening(opening)) => {
                let count = opening.count;
                adds.push((opening, count));
            }
            Some(Content::Readings(readings)) => {
                if let Some((_, to_come)) = adds.last_mut() {
                    *to_come = to_come.saturating_sub(readings.len() as u64);
                }
                readings.into_iter().for_each(&mut found);
            }
            None => holes.push(block),
        }
    }
    holes.sort_by_key(|hole| hole.start);
    let is_last_whole = adds.last().is_none_or(|(_, to_come)| *to_come == 0);
    let (whole, cut): (Vec<_>, Vec<_>) = adds.into_iter().partition(|(_, to_come)| *to_come == 0);
    let came_again = |opening: &Opening| whole.iter().any(|(other, _)| other == opening);
    let cut = cut.into_iter().map(|(opening, _)| opening);
    let not_whole = cut.filter(|opening| !came_again(opening)).collect();
    Ok((Missing { holes, not_whole, lost: Vec::new() }, is_last_whole))
}

fn lost_beside(path: &Path) -> io::Result<Vec<PathBuf>> {
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    let start = format!("{}.{LOST}-", path.file_name().unwrap_or_default().to_string_lossy());
    let mut lost = Vec::new();
    for entry in fs::read_dir(folder.unwrap_or(Path::new(".")))? {
        let name = entry?.file_name();
        if name.to_string_lossy().starts_with(&start) {
            lost.push(path.with_file_name(name));
        }
    }
    lost.sort();
    Ok(lost)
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

/// The lock is a file beside, empty: Windows lets nobody read a file that is locked.
fn lock_of(path: &Path) -> PathBuf {
    let mut lock = path.as_os_str().to_owned();
    lock.push(".lock");
    lock.into()
}

/// An `add` writes one block after the other: read in the middle of it, the file would look cut. Several may read together.
fn wait_for_those_who_add(path: &Path) -> io::Result<Option<File>> {
    match File::open(lock_of(path)) {
        // A copy of the file, for example: nobody adds here.
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        lock => {
            let lock = lock?;
            lock.lock_shared()?;
            Ok(Some(lock))
        }
    }
}

fn parts_in(file: &mut File) -> Result<Parts, Box<dyn Error>> {
    let parts = parts_after(FILE_MARK, file, |packed| content_of(packed).is_some())?;
    parts.ok_or_else(|| "this is not a file of readings".into())
}

enum Content {
    Opening(Opening),
    Readings(Vec<Reading>),
}

/// `None` when the block is damaged: zstd ends each with a checksum.
fn content_of(packed: &[u8]) -> Option<Content> {
    let content = decompress(packed, &DecoderLimits::for_output(MAX_BLOCK_BYTES), None).ok()?;
    match content.first()? {
        &OPENING => unpack_opening(&content).map(Content::Opening).ok(),
        _ => unpack(&content).map(Content::Readings).ok(),
    }
}

/// `None` when there is nothing to add.
fn opening_of(readings: &[Reading]) -> Option<Opening> {
    let times = readings.iter().map(|reading| reading.time_seconds);
    let sensors: BTreeSet<&String> = readings.iter().map(|reading| &reading.sensor).collect();
    Some(Opening {
        count: readings.len() as u64,
        first_seconds: times.clone().min()?,
        last_seconds: times.max()?,
        other_sensors: sensors.len().saturating_sub(NAMES_IN_AN_OPENING) as u64,
        sensors: sensors.into_iter().take(NAMES_IN_AN_OPENING).cloned().collect(),
    })
}

fn pack_opening(opening: &Opening) -> Vec<u8> {
    let (mut names, mut numbers) = (Vec::new(), Vec::new());
    write_leb128(&mut numbers, opening.count);
    write_leb128(&mut numbers, zigzag(opening.first_seconds));
    write_leb128(&mut numbers, zigzag(opening.last_seconds));
    write_leb128(&mut numbers, opening.other_sensors);
    for sensor in &opening.sensors {
        write_name(&mut names, sensor);
    }
    write_container(OPENING, &[&names, &numbers])
}

fn unpack_opening(block: &[u8]) -> Result<Opening, Box<dyn Error>> {
    let [names, numbers] = open_container(block, OPENING)?;
    let mut numbers = StreamCursor::new("numbers", numbers);
    let opening = Opening {
        count: numbers.read_leb128()?,
        first_seconds: numbers.read_zigzag()?,
        last_seconds: numbers.read_zigzag()?,
        other_sensors: numbers.read_leb128()?,
        sensors: read_names(names)?.into_iter().collect(),
    };
    numbers.expect_end()?;
    Ok(opening)
}

/// A sensor hardly changes from one minute to the next. So each value is written as what it adds to the one before, of the
/// same sensor, and each time in the same way: one byte most of the time.
fn pack(readings: &[Reading]) -> Vec<u8> {
    let (mut names, mut numbers) = (Vec::new(), Vec::new());
    let (mut times, mut values) = (Vec::new(), Vec::new());
    let mut number_of = HashMap::new();
    let mut last_values = Vec::new();
    let mut last_time = 0;
    write_leb128(&mut numbers, readings.len() as u64);
    for reading in readings {
        let number = *number_of.entry(&reading.sensor).or_insert_with(|| {
            write_name(&mut names, &reading.sensor);
            last_values.push(0);
            last_values.len() - 1
        });
        write_leb128(&mut numbers, number as u64);
        write_leb128(&mut times, zigzag(reading.time_seconds.wrapping_sub(last_time)));
        write_leb128(&mut values, zigzag(reading.hundredths.wrapping_sub(last_values[number])));
        last_time = reading.time_seconds;
        last_values[number] = reading.hundredths;
    }
    write_container(READINGS, &[&names, &numbers, &times, &values])
}

fn unpack(block: &[u8]) -> Result<Vec<Reading>, Box<dyn Error>> {
    let [names, numbers, times, values] = open_container(block, READINGS)?;
    let mut numbers = StreamCursor::new("numbers", numbers);
    let mut times = StreamCursor::new("times", times);
    let mut values = StreamCursor::new("values", values);

    let mut sensors: Vec<_> = read_names(names)?.into_iter().map(|name| (name, 0_i64)).collect();
    let mut readings = Vec::new();
    let mut time_seconds = 0_i64;
    for _ in 0..numbers.read_count()? {
        let number = numbers.read_leb128_usize()?;
        let (sensor, hundredths) = sensors.get_mut(number).ok_or("a sensor without a name")?;
        time_seconds = time_seconds.wrapping_add(times.read_zigzag()?);
        *hundredths = hundredths.wrapping_add(values.read_zigzag()?);
        readings.push(Reading { time_seconds, sensor: sensor.clone(), hundredths: *hundredths });
    }
    for stream in [numbers, times, values] {
        stream.expect_end()?;
    }
    Ok(readings)
}

fn write_name(names: &mut Vec<u8>, name: &str) {
    write_leb128(names, name.len() as u64);
    names.extend_from_slice(name.as_bytes());
}

fn read_names(names: &[u8]) -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = StreamCursor::new("names", names);
    let mut sensors = Vec::new();
    while names.unread_byte_count() > 0 {
        let length = names.read_leb128_usize()?;
        sensors.push(String::from_utf8(names.read_bytes(length)?.to_vec())?);
    }
    Ok(sensors)
}
