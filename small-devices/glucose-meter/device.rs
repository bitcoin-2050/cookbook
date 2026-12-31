//! In the reader: months of glucose in a memory of 32 KB, one sealed day after the other, around and around.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::collections::VecDeque;
use alloc::vec::Vec;

use bitcoin2050_zstd::{
    ChecksumOption, CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress,
};

use crate::numbers;
use crate::sealed::{ADDED_BYTES, Archive, Kept, NotSealed, Saved, Sealer};

/// An EEPROM of 256 kilobits, the size of a grain of rice.
pub const MEMORY_BYTES: usize = 32 * 1024;
/// What a day holds when the sensor said nothing: it was being changed, or was too far.
pub const NO_MEASURE: i32 = 0;
/// The days that the screen can show. The reader wipes the keys of the older ones: only the doctor opens them.
pub const SHOWN_DAYS: usize = 14;
/// Each day has a key of its own.
pub const MESSAGES_PER_KEY: u32 = 1;

/// Starts each day in the memory, and helps to find it.
pub const DAY_STARTS: u8 = 0xDA;
/// The mark, then the length of what follows.
pub const HEADER_BYTES: usize = 1 + 2;
/// The most that a day takes, sealed in the memory, then opened: a measure every twenty seconds, or three sensors every minute, fit in both. `add` refuses
/// what `open` would refuse.
const LONGEST_DAY_BYTES: usize = 2 * 1024;
const MOST_OPENED_BYTES: usize = 16 * 1024;
/// From 7 to 10, packing takes half the memory that it takes below, for the same size.
const LEVEL: i32 = 9;
/// The four bytes that start every zstd frame, and that take no room here.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

/// One day: its number, and a measure every five minutes, in milligrams per decilitre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    pub number: u16,
    pub measures: Vec<i32>,
}

/// Why a day was not written.
#[derive(Debug, PartialEq, Eq)]
pub enum NotWritten<E> {
    /// It holds more measures than a day may take in the memory: nobody would find it again.
    TooLong,
    NotSealed(NotSealed<E>),
}

pub struct Diary<K> {
    sealer: Sealer<K>,
    /// Opens the days of the screen, and not those before.
    shown: Archive,
    /// The numbers of these days. Some numbers are left out each time that the reader starts again.
    shown_numbers: VecDeque<u32>,
    shown_kept: K,
    /// Where the next day goes. The oldest days are there, and it takes their place.
    next_place: usize,
}

impl<K: Kept> Diary<K> {
    /// When the reader starts, from what its memory holds. `shown` is what `shown_kept` wrote last, or what the pairing gave.
    pub fn new(memory: &[u8], sealer: Sealer<K>, shown: Saved, shown_kept: K) -> Self {
        let mut shown = Archive::new(shown);
        let mut found: Vec<(u32, usize)> =
            days(memory, &mut shown).map(|found| (found.seal_number, found.end)).collect();
        found.sort_unstable();
        let next_place = found.last().map_or(0, |(_, end)| *end);
        let shown_numbers = found.into_iter().map(|(number, _)| number).collect();
        Self { sealer, shown, shown_numbers, shown_kept, next_place }
    }

    /// At midnight. `write` puts one byte in one place of the memory.
    pub fn add(
        &mut self,
        day: &Day,
        mut write: impl FnMut(usize, u8),
    ) -> Result<(), NotWritten<K::Error>> {
        let packed = pack(day).ok_or(NotWritten::TooLong)?;
        let number = self.sealer.next_number();
        let sealed = self.sealer.seal(&packed).map_err(NotWritten::NotSealed)?;
        let [low, high] = (sealed.len() as u16).to_le_bytes();
        for byte in [DAY_STARTS, low, high].into_iter().chain(sealed) {
            write(self.next_place, byte);
            self.next_place = (self.next_place + 1) % MEMORY_BYTES;
        }
        self.shown_numbers.push_back(number);
        let too_many = self.shown_numbers.len().saturating_sub(SHOWN_DAYS);
        self.shown_numbers.drain(..too_many);
        self.forget_the_oldest().map_err(NotWritten::NotSealed)
    }

    /// Wipes the key of the day that leaves the screen.
    fn forget_the_oldest(&mut self) -> Result<(), NotSealed<K::Error>> {
        let oldest = self.shown_numbers.front().copied().unwrap_or(0);
        self.shown.forget_before(oldest).ok_or(NotSealed::KeyWornOut)?;
        self.shown_kept.write(self.shown.saved()).map_err(NotSealed::Kept)
    }

    /// For the screen: the last days, from the oldest. Draw each one as it comes: a small chip has no room for two weeks at once.
    pub fn last_days<'all>(
        &'all mut self,
        memory: &'all [u8],
    ) -> impl Iterator<Item = Day> + use<'all, K> {
        let found = days(memory, &mut self.shown);
        let mut places: Vec<(u32, usize)> =
            found.map(|found| (found.seal_number, found.start)).collect();
        places.sort_unstable();
        places.into_iter().filter_map(|(_, start)| Some(open(memory, start, &mut self.shown)?.day))
    }
}

/// None when the day holds more than a reader opens again.
fn pack(day: &Day) -> Option<Vec<u8>> {
    let mut content = day.number.to_le_bytes().to_vec();
    let rows: Vec<[i32; 1]> = day.measures.iter().map(|measure| [*measure]).collect();
    content.extend(numbers::to_bytes(&rows));

    let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
    // The seal covers everything: no need for a second checksum.
    let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
    let packed = compress(&content, &options).split_off(MAGIC.len());
    let fits =
        content.len() <= MOST_OPENED_BYTES && packed.len() + ADDED_BYTES <= LONGEST_DAY_BYTES;
    fits.then_some(packed)
}

/// A day in a memory.
pub struct Found {
    pub day: Day,
    pub seal_number: u32,
    pub start: usize,
    /// The place after it.
    pub end: usize,
}

/// Every whole day of a memory that these keys open. A day half written, or half replaced by a newer one, is not one of them.
pub fn days<'all>(
    memory: &'all [u8],
    archive: &'all mut Archive,
) -> impl Iterator<Item = Found> + use<'all> {
    let mut start = 0;
    core::iter::from_fn(move || {
        while start < memory.len() {
            if let Some(found) = open(memory, start, archive) {
                // The last one may go on at the beginning.
                start = if found.end > start { found.end } else { memory.len() };
                return Some(found);
            }
            start += 1;
        }
        None
    })
}

fn open(memory: &[u8], start: usize, archive: &mut Archive) -> Option<Found> {
    if memory.get(start) != Some(&DAY_STARTS) {
        return None;
    }
    // The memory is a ring: a day may start at its end, and go on at its beginning.
    let mut bytes = memory.iter().cycle().skip(start + 1).copied();
    let length = usize::from(u16::from_le_bytes([bytes.next()?, bytes.next()?]));
    if !(ADDED_BYTES..=LONGEST_DAY_BYTES).contains(&length) {
        return None;
    }
    let sealed: Vec<u8> = bytes.take(length).collect();
    let (seal_number, packed) = archive.open(&sealed).ok()?;

    let limits = DecoderLimits::for_output(MOST_OPENED_BYTES as u64);
    let content = decompress(&[&MAGIC, packed.as_slice()].concat(), &limits, None).ok()?;
    let (number, measures) = content.split_first_chunk()?;
    let measures = numbers::from_bytes(measures)?.into_iter().map(|[measure]| measure).collect();
    let day = Day { number: u16::from_le_bytes(*number), measures };
    Some(Found { day, seal_number, start, end: (start + HEADER_BYTES + length) % memory.len() })
}
