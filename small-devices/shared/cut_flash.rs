//! For the tests: a flash like the one of a chip, whose power goes when you say, and whose sectors wear out.

#![allow(dead_code, reason = "each device takes what it needs")]

use std::collections::BTreeMap;

use embedded_storage::nor_flash::{
    ErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash,
};

use crate::simulated::Simulated;

const WORD_BYTES: usize = 4;
const SECTOR_BYTES: usize = 4096;
const ERASED: u8 = 0xFF;

#[derive(Debug, PartialEq, Eq)]
pub enum FlashError {
    /// Nothing more is written until the power is back.
    NoPower,
    WornOut,
    NotAligned,
    OutOfBounds,
}

impl NorFlashError for FlashError {
    fn kind(&self) -> NorFlashErrorKind {
        match self {
            Self::NoPower | Self::WornOut => NorFlashErrorKind::Other,
            Self::NotAligned => NorFlashErrorKind::NotAligned,
            Self::OutOfBounds => NorFlashErrorKind::OutOfBounds,
        }
    }
}

/// How a sector fails, once it was erased too many times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wear {
    /// It says that it is not erased, and still takes zeros.
    NotErased,
    /// It takes nothing at all.
    Dead,
    /// It gives an error when it is read too.
    NotRead,
    /// It says nothing: some bits do not come back to ones.
    BitsStay,
    /// The same, for one byte in the middle.
    OneByteStays,
}

impl Wear {
    pub const ALL: [Self; 5] =
        [Self::NotErased, Self::Dead, Self::NotRead, Self::BitsStay, Self::OneByteStays];
}

pub struct CutFlash {
    pub bytes: Vec<u8>,
    /// How many words are written, and sectors erased, before the power goes. It is back when this is `None`.
    pub steps_before_the_cut: Option<u32>,
    pub erased_sectors: u32,
    /// The sectors that are worn out, by their place.
    pub wear: BTreeMap<usize, Wear>,
    /// How many times each sector was erased, or should have been.
    pub erases: BTreeMap<usize, u32>,
    /// Worn out: what is written does not stay.
    pub is_worn: bool,
    chance: Simulated,
}

impl CutFlash {
    pub fn new(sectors: usize) -> Self {
        Self {
            bytes: vec![ERASED; sectors * SECTOR_BYTES],
            steps_before_the_cut: None,
            erased_sectors: 0,
            wear: BTreeMap::new(),
            erases: BTreeMap::new(),
            is_worn: false,
            chance: Simulated::new(1),
        }
    }

    /// Whether this step is the last one, that is done in part.
    fn is_cut_now(&mut self) -> Result<bool, FlashError> {
        match &mut self.steps_before_the_cut {
            None => Ok(false),
            Some(0) => Err(FlashError::NoPower),
            Some(steps) => {
                *steps -= 1;
                Ok(*steps == 0)
            }
        }
    }

    /// How the sector of this address fails.
    fn wear_of(&self, address: usize) -> Option<Wear> {
        self.wear.get(&(address / SECTOR_BYTES)).copied()
    }

    fn any_bits(&mut self) -> u8 {
        self.chance.below(256).cast_unsigned() as u8
    }
}

impl ErrorType for CutFlash {
    type Error = FlashError;
}

impl ReadNorFlash for CutFlash {
    const READ_SIZE: usize = 1;

    fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), FlashError> {
        let start = offset as usize;
        let read = self.bytes.get(start..start + bytes.len()).ok_or(FlashError::OutOfBounds)?;
        if self.wear_of(start) == Some(Wear::NotRead) {
            return Err(FlashError::WornOut);
        }
        bytes.copy_from_slice(read);
        Ok(())
    }

    fn capacity(&self) -> usize {
        self.bytes.len()
    }
}

impl NorFlash for CutFlash {
    const WRITE_SIZE: usize = WORD_BYTES;
    const ERASE_SIZE: usize = SECTOR_BYTES;

    fn erase(&mut self, from: u32, to: u32) -> Result<(), FlashError> {
        let (from, to) = (from as usize, to as usize);
        if !from.is_multiple_of(SECTOR_BYTES) || !to.is_multiple_of(SECTOR_BYTES) {
            return Err(FlashError::NotAligned);
        }
        if to > self.bytes.len() {
            return Err(FlashError::OutOfBounds);
        }
        for sector in (from..to).step_by(SECTOR_BYTES) {
            let is_cut = self.is_cut_now()?;
            self.erased_sectors += 1;
            *self.erases.entry(sector / SECTOR_BYTES).or_default() += 1;
            let wear = self.wear_of(sector);
            if matches!(wear, Some(Wear::NotErased | Wear::Dead | Wear::NotRead)) {
                return Err(FlashError::WornOut);
            }
            for place in sector..sector + SECTOR_BYTES {
                let turned = if is_cut { self.any_bits() } else { ERASED };
                self.bytes[place] |= turned;
            }
            let bytes = &mut self.bytes[sector..sector + SECTOR_BYTES];
            match wear {
                Some(Wear::BitsStay) => bytes.iter_mut().step_by(3).for_each(|byte| *byte &= 0x7F),
                Some(Wear::OneByteStays) => bytes[1_500] = 0,
                _ => {}
            }
        }
        Ok(())
    }

    /// A flash only turns ones into zeros.
    fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), FlashError> {
        let start = offset as usize;
        if !start.is_multiple_of(WORD_BYTES) || !bytes.len().is_multiple_of(WORD_BYTES) {
            return Err(FlashError::NotAligned);
        }
        if start + bytes.len() > self.bytes.len() {
            return Err(FlashError::OutOfBounds);
        }
        if matches!(self.wear_of(start), Some(Wear::Dead | Wear::NotRead)) {
            return Err(FlashError::WornOut);
        }
        for (word, content) in (start..).step_by(WORD_BYTES).zip(bytes.chunks(WORD_BYTES)) {
            let is_cut = self.is_cut_now()?;
            for (place, byte) in (word..).zip(content) {
                let left_as_they_were = if is_cut || self.is_worn { self.any_bits() } else { 0 };
                self.bytes[place] &= byte | left_as_they_were;
            }
        }
        Ok(())
    }
}
