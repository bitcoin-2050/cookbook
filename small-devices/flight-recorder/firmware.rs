//! The recorder on a board. The computer plays the machine, over the cable, and the log goes in a flash: the one of the chip here, a W25Q on
//! its own wires in yours, with any driver that has the trait `NorFlash`.

use alloc::vec::Vec;
use core::cell::RefCell;
use core::convert::Infallible;

use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{Flash, MESSAGES_PER_KEY, NotWritten, Recorder};
use crate::on_board::{Computer, Stopped};
use crate::sealed::Sealer;

/// What the board says when its chip takes nothing any more. It goes on with the next lines.
pub const REFUSED: &[u8] = b"the chip refuses the log: change it";
/// What the computer asks when it plays a shock.
pub const SHOCK: &[u8] = b"shock";
/// How much of the log the board gives at once, over the cable.
pub const COPIED_BYTES: usize = 1024;

/// Where things are in the flash.
pub struct Places {
    pub keys_start: u32,
    pub log_start: u32,
    pub log_sectors: u32,
}

pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    places: &Places,
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let (key, sectors) = computer.present_key(flash, places.keys_start, MESSAGES_PER_KEY)?;
    let log = Log { flash, start: places.log_start, sectors: places.log_sectors };
    let recorder = Recorder::new(log, Sealer::new(key, sectors));
    let mut recorder = recorder.map_err(|_| Stopped("the chip is not read"))?;
    loop {
        let (kind, content) = computer.asks()?;
        let mut said = Vec::new();
        let written = match kind {
            Kind::Measure => recorder.write_line(&alloc::string::String::from_utf8_lossy(&content)),
            _ if content == SHOCK => recorder.save(),
            // The computer copies the log: from which byte, on four bytes. With your chip, a clip and a reader do it.
            _ => {
                if let Ok(place) = content.try_into().map(u32::from_be_bytes) {
                    said.resize(COPIED_BYTES, 0);
                    let copied = flash.borrow_mut().read(places.log_start + place, &mut said);
                    copied.map_err(|_| Stopped("the chip is not read"))?;
                }
                Ok(())
            }
        };
        match written {
            Ok(()) => computer.done(&said)?,
            // The lines wait in the memory. In your machine, light a lamp.
            Err(NotWritten::Flash(_) | NotWritten::WornOut) => computer.done(REFUSED)?,
            Err(NotWritten::NotSealed(reason)) => return Err(reason.into()),
        }
    }
}

/// The part of a flash that holds the log.
pub struct Log<'flash, F> {
    pub flash: &'flash RefCell<F>,
    pub start: u32,
    pub sectors: u32,
}

impl<F: NorFlash> Log<'_, F> {
    fn address(&self, sector: u32) -> u32 {
        self.start + sector * F::ERASE_SIZE as u32
    }
}

impl<F: NorFlash> Flash for Log<'_, F> {
    type Error = F::Error;

    fn sectors(&self) -> u32 {
        self.sectors
    }

    fn read(&self, sector: u32, offset: usize, bytes: &mut [u8]) -> Result<(), F::Error> {
        self.flash.borrow_mut().read(self.address(sector) + offset as u32, bytes)
    }

    fn erase(&mut self, sector: u32) -> Result<(), F::Error> {
        self.flash.borrow_mut().erase(self.address(sector), self.address(sector + 1))
    }

    /// Some chips write four bytes at once, on places that are multiples of four. The ones that fill up are 0xFF: over what is written
    /// already, a flash takes them and changes nothing.
    fn write(&mut self, sector: u32, offset: usize, bytes: &[u8]) -> Result<(), F::Error> {
        let before = offset % F::WRITE_SIZE;
        let mut padded = alloc::vec![0xFF; before];
        padded.extend(bytes);
        padded.resize(padded.len().next_multiple_of(F::WRITE_SIZE), 0xFF);
        let start = self.address(sector) + (offset - before) as u32;
        self.flash.borrow_mut().write(start, &padded)
    }
}
