//! In the flash of the chip: the present key of a line. A cut of power, at any moment, leaves the one before or this one, whole.
//!
//! It takes two sectors. The records go one after the other, and each is wiped once the next one is there. When a sector is full, the
//! next record starts the other one, which is erased first: at every moment, one of the two holds a whole record.
//!
//! A place that does not keep its record is left for the next one. When a whole sector is worn out, the other one goes on alone. It is then erased
//! under the present key: only there, a cut of power in this tenth of a second loses it, and the device has to be paired again.
//!
//! The crate of your chip gives to its flash the trait `NorFlash`, of `embedded-storage`. This flash must take zeros over what is
//! written, as those of the nRF52, the RP2040, the ESP32 and the STM32F4 do. Some newer ones, the STM32H7 or the STM32L5, take each
//! place once.

#![allow(dead_code, reason = "each device takes what it needs")]

use core::cell::RefCell;

use embedded_storage::nor_flash::NorFlash;
use zeroize::Zeroizing;

use crate::sealed::{KEY_BYTES, Kept, PairingKey, Saved};

/// The saved key, a few bytes that are not used, then the check. A chip writes 4 bytes at once, or 16: both go in this.
const RECORD_BYTES: usize = (Saved::BYTES + CHECK_BYTES).next_multiple_of(16);
const CHECK_BYTES: usize = 4;
const CONTENT_BYTES: usize = RECORD_BYTES - CHECK_BYTES;
/// Which line, and the number of its next message: of two records of a line, the later one has the greater bytes here.
const NUMBER_BYTES: usize = 9;
const ERASED: u8 = 0xFF;
/// The sectors that a line takes.
pub const SECTORS: u32 = 2;

type Record = Zeroizing<[u8; RECORD_BYTES]>;

/// Why a key was not kept.
#[derive(Debug, PartialEq, Eq)]
pub enum NotKept<E> {
    /// The chip refused.
    Flash(E),
    /// The bytes that were written do not come back, in either sector: this flash was erased too many times.
    WornOut,
}

/// The two sectors of one line. Several lines, and the rest of your program, may share the flash.
pub struct KeySectors<'flash, F> {
    flash: &'flash RefCell<F>,
    /// Where the first sector starts, in the flash.
    start: u32,
    /// Where the last record is, counted in records.
    last: Option<u32>,
}

impl<'flash, F: NorFlash> KeySectors<'flash, F> {
    const RECORDS_PER_SECTOR: u32 = (F::ERASE_SIZE / RECORD_BYTES) as u32;

    /// When the device starts: the key that was written last, or none in a device that was not paired yet. `start` is the place of the first
    /// sector: choose one that your program does not reach.
    pub fn open(flash: &'flash RefCell<F>, start: u32) -> Result<(Self, Option<Saved>), F::Error> {
        let mut sectors = Self { flash, start, last: None };
        let mut newest = Record::new([0; RECORD_BYTES]);
        let mut present = None;
        for place in 0..SECTORS * Self::RECORDS_PER_SECTOR {
            let record = sectors.read(place)?;
            let content = content_of(&record);
            let Some(Ok(saved)) = content.map(|bytes| Saved::from_bytes(&bytes[..Saved::BYTES]))
            else {
                continue;
            };
            if record[..NUMBER_BYTES] > newest[..NUMBER_BYTES] {
                (newest, present, sectors.last) = (record, Some(saved), Some(place));
            }
        }
        sectors.wipe_the_others()?;
        Ok((sectors, present))
    }

    /// The power may have gone before the last key was wiped, or while the next one was written. A sector that is worn out may refuse: its old key
    /// stays there, and the device goes on.
    fn wipe_the_others(&mut self) -> Result<(), F::Error> {
        for place in 0..SECTORS * Self::RECORDS_PER_SECTOR {
            let record = self.read(place)?;
            let is_free = record.iter().all(|byte| *byte == ERASED || *byte == 0);
            if Some(place) != self.last && !is_free {
                self.wipe(place).ok();
            }
        }
        Ok(())
    }

    /// Writes a record in this place, and reads it back. What stands there, a record that was cut for example, stays until the sector is erased.
    fn put(&self, place: u32, record: &Record) -> Result<(), NotKept<F::Error>> {
        let address = self.address(place);
        if place.is_multiple_of(Self::RECORDS_PER_SECTOR) {
            let sector_end = address + F::ERASE_SIZE as u32;
            self.flash.borrow_mut().erase(address, sector_end).map_err(NotKept::Flash)?;
        }
        if self.read(place).map_err(NotKept::Flash)?.iter().any(|byte| *byte != ERASED) {
            return Err(NotKept::WornOut);
        }
        self.flash.borrow_mut().write(address, record.as_slice()).map_err(NotKept::Flash)?;
        if self.read(place).map_err(NotKept::Flash)? != *record {
            self.wipe(place).map_err(NotKept::Flash)?;
            return Err(NotKept::WornOut);
        }
        Ok(())
    }

    fn read(&self, place: u32) -> Result<Record, F::Error> {
        let mut record = Record::new([0; RECORD_BYTES]);
        self.flash.borrow_mut().read(self.address(place), record.as_mut_slice())?;
        Ok(record)
    }

    /// A flash takes zeros over what is written, without an erase.
    fn wipe(&self, place: u32) -> Result<(), F::Error> {
        self.flash.borrow_mut().write(self.address(place), &[0; RECORD_BYTES])
    }

    fn address(&self, place: u32) -> u32 {
        let (sector, record) = (place / Self::RECORDS_PER_SECTOR, place % Self::RECORDS_PER_SECTOR);
        self.start + sector * F::ERASE_SIZE as u32 + record * RECORD_BYTES as u32
    }
}

impl<F: NorFlash> Kept for KeySectors<'_, F> {
    type Error = NotKept<F::Error>;

    fn write(&mut self, saved: &Saved) -> Result<(), Self::Error> {
        let record = record_of(&saved.without_the_late().to_bytes());
        let places = SECTORS * Self::RECORDS_PER_SECTOR;
        let next = self.last.map_or(0, |last| last + 1);
        let mut refused = NotKept::WornOut;
        // What is left of this sector, then the other one. The last places are those of this sector again, erased under the present key.
        for place in (next..next + places).map(|place| place % places) {
            match self.put(place, &record) {
                Ok(()) => {
                    // From here on, this key is the present one. The last one goes.
                    let last = self.last.replace(place).filter(|last| *last != place);
                    return last.map_or(Ok(()), |last| self.wipe(last)).map_err(NotKept::Flash);
                }
                Err(reason) => refused = reason,
            }
        }
        Err(refused)
    }
}

/// For what stays the same: 280 bytes at most, alone in the sector that starts here. None when nothing was written there, or not to its end.
pub fn read_alone<F: NorFlash>(
    flash: &RefCell<F>,
    start: u32,
) -> Result<Option<Zeroizing<[u8; CONTENT_BYTES]>>, F::Error> {
    let mut record = Record::new([0; RECORD_BYTES]);
    flash.borrow_mut().read(start, record.as_mut_slice())?;
    Ok(content_of(&record).and_then(|content| content.try_into().ok()).map(Zeroizing::new))
}

pub fn write_alone<F: NorFlash>(
    flash: &RefCell<F>,
    start: u32,
    content: &[u8],
) -> Result<(), NotKept<F::Error>> {
    let end = start + F::ERASE_SIZE as u32;
    flash.borrow_mut().erase(start, end).map_err(NotKept::Flash)?;
    let record = record_of(content);
    flash.borrow_mut().write(start, record.as_slice()).map_err(NotKept::Flash)?;
    let written = read_alone(flash, start).map_err(NotKept::Flash)?;
    let is_there = written.is_some_and(|written| written.starts_with(content));
    if is_there { Ok(()) } else { Err(NotKept::WornOut) }
}

/// For a device that has sessions: its pairing key. None before the pairing.
pub fn read_pairing_key<F: NorFlash>(
    flash: &RefCell<F>,
    start: u32,
) -> Result<Option<PairingKey>, F::Error> {
    let content = read_alone(flash, start)?;
    Ok(content.and_then(|content| PairingKey::new(&content[..KEY_BYTES]).ok()))
}

fn record_of(kept: &[u8]) -> Record {
    let mut record = Record::new([0; RECORD_BYTES]);
    let (content, check) = record.split_at_mut(CONTENT_BYTES);
    content[..kept.len()].copy_from_slice(kept);
    check.copy_from_slice(&check_of(content));
    record
}

/// What a record holds, unless a cut of power left it in pieces.
fn content_of(record: &[u8; RECORD_BYTES]) -> Option<&[u8]> {
    let (content, check) = record.split_at(CONTENT_BYTES);
    (check_of(content) == check).then_some(content)
}

/// CRC-32, the one of zip files (ISO 3309). It comes last in a record: one that was cut, or half wiped, does not have it.
fn check_of(bytes: &[u8]) -> [u8; CHECK_BYTES] {
    const REVERSED_POLYNOMIAL: u32 = 0xEDB8_8320;
    let mut check = u32::MAX;
    for byte in bytes {
        check ^= u32::from(*byte);
        for _ in 0..u8::BITS {
            let is_odd = check & 1 == 1;
            check >>= 1;
            if is_odd {
                check ^= REVERSED_POLYNOMIAL;
            }
        }
    }
    (!check).to_le_bytes()
}
