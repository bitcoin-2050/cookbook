//! What the programs take from an ESP32-C3: a memory to work in, the serial port of the cable, random bytes, and the flash.

use core::cell::RefCell;
use core::panic::PanicInfo;

use embedded_storage::nor_flash::{ErrorType, NorFlash, ReadNorFlash};
use esp_bootloader_esp_idf::ota_updater::OtaUpdater;
use esp_bootloader_esp_idf::partitions::{
    Error, FlashRegion, FlashStorage, PARTITION_TABLE_MAX_LEN, PartitionEntry, read_partition_table,
};
use esp_hal::Blocking;
use esp_hal::clock::CpuClock;
use esp_hal::flash;
use esp_hal::peripherals::MMU_TABLE;
use esp_hal::rng::{Trng, TrngSource};
use esp_hal::uart::{self, Uart};

use crate::HEAP_BYTES;
use crate::cable::{Cable, Wire};

// The loader of the chip wants this in front of the program.
esp_bootloader_esp_idf::esp_app_desc!();

pub const SECTOR_BYTES: u32 = 4096;
/// The partition `device` of `partitions.csv`: the keys first, and the marks of an update in its last sector.
pub const KEYS_START: u32 = 0xB000;
pub const MARKS_START: u32 = 0xF000;
/// Each of the two halves for a program.
pub const HALF_BYTES: usize = 0xA_0000;

pub struct Chip {
    pub cable: Cable<SerialPort>,
    pub flash: RefCell<Partitions>,
    pub random: Trng,
    /// The random generator takes the noise of this converter, as long as it is here.
    _noise: TrngSource<'static>,
}

/// Once, before anything else.
pub fn start() -> Result<Chip, Error> {
    let chip = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(size: HEAP_BYTES);
    // The pins of the serial port of the module. The speed is 115,200 bits a second.
    let port = Uart::new(chip.UART0, uart::Config::default()).map_err(|_| Error::Invalid)?;
    let port = port.with_rx(chip.GPIO20).with_tx(chip.GPIO21);
    let noise = TrngSource::new(chip.RNG, chip.ADC1);
    let flash = FlashStorage::new(chip.FLASH, flash::Config::default());
    Ok(Chip {
        cable: Cable(SerialPort(port)),
        flash: RefCell::new(Partitions::read(flash.map_err(|_| Error::Invalid)?)?),
        random: Trng::try_new().map_err(|_| Error::Invalid)?,
        _noise: noise,
    })
}

/// A device that nobody watches starts again: its keys are in the flash, and it goes on.
pub fn start_again() -> ! {
    esp_hal::system::software_reset()
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    start_again()
}

pub struct SerialPort(Uart<'static, Blocking>);

#[derive(Debug)]
pub struct PortError;

impl Wire for SerialPort {
    type Error = PortError;

    fn read(&mut self, bytes: &mut [u8]) -> Result<(), PortError> {
        let mut came = 0;
        while came < bytes.len() {
            came += self.0.read(&mut bytes[came..]).map_err(|_| PortError)?;
        }
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), PortError> {
        let mut gone = 0;
        while gone < bytes.len() {
            gone += self.0.write(&bytes[gone..]).map_err(|_| PortError)?;
        }
        self.0.flush().map_err(|_| PortError)
    }
}

/// The parts of the flash where a program may write: the partition `device`, and the half that does not run. The places are those of the
/// whole flash.
pub struct Partitions {
    flash: FlashStorage<'static>,
    device: PartitionEntry,
    running: PartitionEntry,
    spare: PartitionEntry,
}

impl Partitions {
    fn read(mut flash: FlashStorage<'static>) -> Result<Self, Error> {
        let mut bytes = [0; PARTITION_TABLE_MAX_LEN];
        let table = read_partition_table(&mut flash, &mut bytes)?;
        let running = table.booted_partition()?.ok_or(Error::Invalid)?;
        let device = table.iter().find(|part| part.offset() == KEYS_START);
        let spare = table.iter().find(|part| {
            part.partition_type() != running.partition_type() && part.len() == running.len()
        });
        let (device, spare) = device.zip(spare).ok_or(Error::Invalid)?;
        Ok(Self { flash, device, running, spare })
    }

    pub fn running_start(&self) -> u32 {
        self.running.offset()
    }

    pub fn spare_start(&self) -> u32 {
        self.spare.offset()
    }

    /// At the next start, the loader of the chip takes the other half.
    pub fn choose_the_spare(&mut self) -> Result<(), Error> {
        let mut bytes = [0; PARTITION_TABLE_MAX_LEN];
        OtaUpdater::new(&mut self.flash, &mut bytes)?.activate_next_partition()
    }

    /// The partition where these bytes are, and their place in it.
    fn part(
        &mut self,
        start: u32,
        length: usize,
    ) -> Result<(FlashRegion<'_, 'static>, u32), Error> {
        let end = start + length as u32;
        let holds =
            |part: &&PartitionEntry| start >= part.offset() && end <= part.offset() + part.len();
        let part = [&self.device, &self.spare].into_iter().find(holds).ok_or(Error::OutOfBounds)?;
        Ok((part.as_flash_region(&mut self.flash)?, start - part.offset()))
    }
}

impl ErrorType for Partitions {
    type Error = Error;
}

impl ReadNorFlash for Partitions {
    const READ_SIZE: usize = 1;

    fn read(&mut self, start: u32, bytes: &mut [u8]) -> Result<(), Error> {
        let (mut part, place) = self.part(start, bytes.len())?;
        part.read(place, bytes)
    }

    fn capacity(&self) -> usize {
        self.flash.capacity()
    }
}

impl NorFlash for Partitions {
    const WRITE_SIZE: usize = 4;
    const ERASE_SIZE: usize = SECTOR_BYTES as usize;

    fn erase(&mut self, from: u32, to: u32) -> Result<(), Error> {
        let (mut part, place) = self.part(from, (to - from) as usize)?;
        part.erase(place, place + to - from)
    }

    fn write(&mut self, start: u32, bytes: &[u8]) -> Result<(), Error> {
        let (mut part, place) = self.part(start, bytes.len())?;
        part.write(place, bytes)
    }
}

/// The processor sees the flash through a table of 128 pages of 64 KB, from this address on. The program takes the first pages.
const WINDOW_START: u32 = 0x3C00_0000;
const PAGE_BYTES: u32 = 0x1_0000;
/// The second half of the table shows the whole flash, 4 MB, page after page.
const FIRST_PAGE: u32 = 64;

unsafe extern "C" {
    /// In the ROM of the chip: what was read before from these addresses is read again.
    fn Cache_Invalidate_Addr(address: u32, bytes: u32);
}

/// The flash as the processor reads it: nothing is copied. Nobody may write in this part while these bytes are read.
pub fn in_place(start: u32, length: usize) -> &'static [u8] {
    let end = start + length as u32;
    for page in start / PAGE_BYTES..end.div_ceil(PAGE_BYTES) {
        let entry = MMU_TABLE::regs().entry((FIRST_PAGE + page) as usize);
        entry.write(|entry| entry.invalid().set_bit());
        entry.write(|entry| {
            // SAFETY: a page of the flash, in a place of the table that no program takes.
            unsafe { entry.paddr().bits(page as u8) };
            entry.invalid().clear_bit()
        });
    }
    let address = WINDOW_START + FIRST_PAGE * PAGE_BYTES + start;
    // SAFETY: these addresses were mapped just above, and the callers write in this part only once they have let these bytes go.
    unsafe {
        Cache_Invalidate_Addr(address, length as u32);
        core::slice::from_raw_parts(address as *const u8, length)
    }
}
