//! In the machine: the log goes to a flash chip piece by piece, each one sealed, and each one read without the others.

#![allow(dead_code, reason = "each program takes what it needs")]

use alloc::vec::Vec;

use bitcoin2050_zstd::{ChecksumOption, CompressionLevel, EncoderOptions, compress};

use crate::sealed::{ADDED_BYTES, Kept, NotSealed, Sealer};

/// A flash chip erases this much at once.
pub const SECTOR_BYTES: usize = 4096;
/// The number of the sector, then the same number with every bit turned: an erased or half written place cannot look like it.
pub const HEADER_BYTES: usize = 8;
/// In the place of its number, in front of a sector that is worn out. A flash takes zeros over what is written, and nothing else.
pub const WORN_OUT: [u8; HEADER_BYTES] = [0; HEADER_BYTES];
/// In front of each piece: its length, then the same with every bit turned. One bit that wears out there does not hide the pieces behind it.
pub const LENGTH_BYTES: usize = 4;
/// Under the seal, in front of the text: the number of the piece that comes before this one in the log, then what happened between the two. Who
/// reads the chip sees where a piece is missing.
pub const LINK_BYTES: usize = 8;
/// Between two pieces: nothing, the text goes on. Any other number is that of the bytes that the chip refused, and that the memory could not hold.
pub const GOES_ON: u32 = 0;
/// Between two pieces: the recorder started again.
pub const STARTED_AGAIN: u32 = u32::MAX;
/// A new key every minute or so.
pub const MESSAGES_PER_KEY: u32 = 224;

/// From 7 to 10, packing takes half the memory that it takes below, for the same size.
const LEVEL: i32 = 9;
/// Every zstd frame starts with the same four bytes. They take no room on the chip: the reader puts them back.
const MAGIC_BYTES: usize = 4;
/// The text that waits in memory for the next piece: what a cut of power costs. Twice as much fills the chip 8 % less, and packing it
/// takes twice the memory.
const PIECE_TEXT_BYTES: usize = 4_000;
/// What the memory keeps of the log when the chip takes nothing: the last lines.
const MOST_WAITING_BYTES: usize = 2 * PIECE_TEXT_BYTES;
/// These lines and the next one. It is taken at the start: a memory that grows needs twice the room, on the day when the chip is at its end.
const WAITING_ROOM_BYTES: usize = 8 * 1024;
/// With less room than this, a piece goes to the next sector.
const SMALLEST_ROOM_BYTES: usize = 200;
/// How many sectors a line tries, one after the other: erasing one that is worn out may take half a second, and the machine waits.
const SECTORS_PER_LINE: u32 = 4;
/// The same when the machine stops: it has more time, and these lines have no other chance.
const SECTORS_PER_SAVE: u32 = 32;

/// The flash chip: write these four functions with the driver of yours.
///
/// Sectors wear out, one after the other. Do nothing about it here: when the driver gives an error, give it, and when it gives none, the bytes that
/// come back are wrong, and the recorder sees it. It reads back all that it writes, and goes to the next sector.
pub trait Flash {
    type Error;

    fn sectors(&self) -> u32;
    /// Reads a part of a sector, `offset` bytes after its start.
    fn read(&self, sector: u32, offset: usize, bytes: &mut [u8]) -> Result<(), Self::Error>;
    fn erase(&mut self, sector: u32) -> Result<(), Self::Error>;
    /// Writes in an erased part of a sector, or zeros over what is written.
    fn write(&mut self, sector: u32, offset: usize, bytes: &[u8]) -> Result<(), Self::Error>;
}

/// Why a line is not on the chip. It waits in the memory, with those before it, and goes with the next one. Tell somebody: a lamp, a buzzer.
#[derive(Debug, PartialEq, Eq)]
pub enum NotWritten<F, K> {
    /// The chip refused.
    Flash(F),
    /// What was written does not come back, in several sectors one after the other: this chip is at its end.
    WornOut,
    NotSealed(NotSealed<K>),
}

type Written<T, F, K> = Result<T, NotWritten<<F as Flash>::Error, <K as Kept>::Error>>;

pub struct Recorder<F, K> {
    flash: F,
    /// Its numbers are in the flash of the microcontroller, and not on the chip of the log: somebody could erase that one, and make two
    /// pieces have the same number.
    sealer: Sealer<K>,
    /// Of the next sector. The chip is a ring: the oldest sector is the next to go.
    next_number: u32,
    /// How many sectors after this one were tried since, and took nothing.
    passed: u32,
    sector: u32,
    room_bytes: usize,
    /// The number of the last piece that was written, before the recorder started or since.
    last_piece: Option<u32>,
    /// What happened since that piece.
    since: u32,
    waiting: Vec<u8>,
}

impl<F: Flash, K: Kept> Recorder<F, K> {
    /// When the machine starts: goes on after the last sector that was written. A sector that is not read stops nothing, and a chip that does not
    /// answer at all is an error: nobody knows where its log ends.
    pub fn new(flash: F, sealer: Sealer<K>) -> Result<Self, F::Error> {
        let (mut next_number, mut last_piece) = (0, None);
        let (mut is_read, mut refused) = (false, None);
        for sector in 0..flash.sectors() {
            match look_at(&flash, sector) {
                Ok(Some((number, piece))) => {
                    next_number = next_number.max(number + 1);
                    last_piece = last_piece.max(piece.map(|piece| (number, piece)));
                    is_read = true;
                }
                Ok(None) => is_read = true,
                Err(error) => refused = Some(error),
            }
        }
        if let Some(error) = refused.filter(|_| !is_read) {
            return Err(error);
        }
        Ok(Self {
            flash,
            sealer,
            next_number,
            passed: 0,
            sector: 0,
            room_bytes: 0,
            last_piece: last_piece.map(|(_, piece)| piece),
            since: STARTED_AGAIN,
            waiting: Vec::with_capacity(WAITING_ROOM_BYTES),
        })
    }

    pub fn write_line(&mut self, line: &str) -> Written<(), F, K> {
        self.waiting.extend(line.as_bytes());
        self.waiting.push(b'\n');
        while self.waiting.len() >= PIECE_TEXT_BYTES {
            self.write_piece(SECTORS_PER_LINE).inspect_err(|_| self.keep_the_last_lines())?;
        }
        Ok(())
    }

    /// Writes what waits. Call it when the machine stops by itself, or when it feels a shock. After an error, call it again: it goes on with the
    /// next sectors.
    pub fn save(&mut self) -> Written<(), F, K> {
        while !self.waiting.is_empty() {
            self.write_piece(SECTORS_PER_SAVE)?;
        }
        Ok(())
    }

    /// A sector that does not take the piece is left there, and the same text goes in the next one.
    fn write_piece(&mut self, most_sectors: u32) -> Written<(), F, K> {
        let mut tries = 1;
        loop {
            match self.try_piece() {
                Err(NotWritten::Flash(_) | NotWritten::WornOut) if tries < most_sectors => {
                    tries += 1;
                }
                written => return written,
            }
        }
    }

    fn try_piece(&mut self) -> Written<(), F, K> {
        if self.room_bytes < SMALLEST_ROOM_BYTES {
            self.start_sector()?;
        }
        let (text_bytes, packed) = self.fill_room();
        let number = self.sealer.next_number();
        let before = self.last_piece.unwrap_or(number);
        let link = [before, self.since].map(u32::to_be_bytes).concat();
        let sealed = self.sealer.seal(&[link, packed].concat()).map_err(NotWritten::NotSealed)?;
        let length = sealed.len() as u16;
        let piece = [&length.to_le_bytes()[..], &(!length).to_le_bytes(), &sealed].concat();

        let offset = SECTOR_BYTES - self.room_bytes;
        // If the chip does not take it, a part of it may be there: the next piece starts another sector.
        let room_bytes = core::mem::take(&mut self.room_bytes);
        self.write_and_read_back(offset, &piece)?;
        self.room_bytes = room_bytes - piece.len();
        (self.last_piece, self.since) = (Some(number), GOES_ON);
        self.waiting.drain(..text_bytes);
        Ok(())
    }

    /// Starts the next sector. When it does not take its number, it is worn out: zeros say so, and it is not tried again.
    fn start_sector(&mut self) -> Written<(), F, K> {
        let sectors = self.flash.sectors();
        // The other half of the ring holds the last minutes: a chip that refuses everything for a while does not lead there.
        let half = (sectors / 2).max(1);
        // When all of this half is marked, the marks are wrong: the chip was too cold for an hour, or had too little power. It is tried again.
        let mut steps = self.passed..half;
        let step = steps.find(|step| !self.is_marked((self.next_number + step) % sectors));
        let step = step.unwrap_or(self.passed % half);
        let number = self.next_number + step;
        self.sector = number % sectors;

        let header = [number.to_le_bytes(), (!number).to_le_bytes()].concat();
        let erased = self.flash.erase(self.sector).map_err(NotWritten::Flash);
        erased.and_then(|()| self.write_and_read_back(0, &header)).inspect_err(|_| {
            self.passed = step + 1;
            // When the chip refuses this too, the sector stays without a mark, and is tried again in its turn.
            self.flash.write(self.sector, 0, &WORN_OUT).ok();
        })?;
        (self.next_number, self.passed) = (number + 1, 0);
        self.room_bytes = SECTOR_BYTES - HEADER_BYTES;
        Ok(())
    }

    fn is_marked(&self, sector: u32) -> bool {
        let mut header = [0; HEADER_BYTES];
        self.flash.read(sector, 0, &mut header).is_ok() && header == WORN_OUT
    }

    fn write_and_read_back(&mut self, offset: usize, bytes: &[u8]) -> Written<(), F, K> {
        self.flash.write(self.sector, offset, bytes).map_err(NotWritten::Flash)?;
        let mut back = [0; 64];
        for (part, offset) in bytes.chunks(back.len()).zip((offset..).step_by(back.len())) {
            let back = &mut back[..part.len()];
            self.flash.read(self.sector, offset, back).map_err(NotWritten::Flash)?;
            if back != part {
                return Err(NotWritten::WornOut);
            }
        }
        Ok(())
    }

    /// The chip takes nothing, and the memory is small: the oldest lines go, and the log will say how much is lost.
    fn keep_the_last_lines(&mut self) {
        let too_many = self.waiting.len().saturating_sub(MOST_WAITING_BYTES);
        if too_many == 0 {
            return;
        }
        let end = self.waiting.iter().skip(too_many).position(|byte| *byte == b'\n');
        let lost = end.map_or(self.waiting.len(), |end| too_many + end + 1);
        self.waiting.drain(..lost);
        self.since = self.since.saturating_add(lost as u32);
    }

    /// A piece that fits in the sector, and how much of the text it holds.
    fn fill_room(&self) -> (usize, Vec<u8>) {
        let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
        // The seal covers everything: no need for a second checksum.
        let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
        let room_bytes = self.room_bytes - LENGTH_BYTES - ADDED_BYTES - LINK_BYTES;
        let mut text = self.waiting.get(..PIECE_TEXT_BYTES).unwrap_or(&self.waiting);
        loop {
            let packed = compress(text, &options).split_off(MAGIC_BYTES);
            if packed.len() <= room_bytes {
                return (text.len(), packed);
            }
            // Too long: less text, in proportion. What is left goes in the next piece.
            text = text.get(..text.len() * room_bytes / packed.len()).unwrap_or_default();
        }
    }
}

/// The number that starts a sector, if one was written there. No chip lives long enough for half of the numbers: a greater one is damage.
pub fn sector_number(header: [u8; HEADER_BYTES]) -> Option<u32> {
    let [a, b, c, d, rest @ ..] = header;
    let number = u32::from_le_bytes([a, b, c, d]);
    (u32::from_le_bytes(rest) == !number && number < 1 << 31).then_some(number)
}

/// The length that starts a piece, if one was written there.
pub fn piece_length(start: [u8; LENGTH_BYTES]) -> Option<usize> {
    let [a, b, rest @ ..] = start;
    let length = u16::from_le_bytes([a, b]);
    (u16::from_le_bytes(rest) == !length).then_some(length.into())
}

/// The number of a sector, and that of its last piece, which is in front of its seal for all to read. Nothing for a sector without a number.
fn look_at<F: Flash>(flash: &F, sector: u32) -> Result<Option<(u32, Option<u32>)>, F::Error> {
    let mut header = [0; HEADER_BYTES];
    flash.read(sector, 0, &mut header)?;
    let Some(sector_number) = sector_number(header) else {
        return Ok(None);
    };
    let (mut offset, mut last_piece) = (HEADER_BYTES, None);
    while offset + LENGTH_BYTES + ADDED_BYTES <= SECTOR_BYTES {
        let (mut length, mut number) = ([0; LENGTH_BYTES], [0; 4]);
        flash.read(sector, offset, &mut length)?;
        flash.read(sector, offset + LENGTH_BYTES, &mut number)?;
        let Some(length) = piece_length(length) else {
            break;
        };
        last_piece = Some(u32::from_be_bytes(number));
        offset += LENGTH_BYTES + length;
    }
    Ok(Some((sector_number, last_piece)))
}
