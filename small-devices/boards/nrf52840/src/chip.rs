//! What the programs take from an nRF52840: a memory to work in, the serial port of the cable, random bytes, and the flash.
//!
//! The pins are those of the development kit of Nordic, whose USB connector carries the serial port. Change them for your board.

use core::cell::RefCell;
use core::mem::MaybeUninit;
use core::panic::PanicInfo;

use cortex_m::peripheral::SCB;
use embassy_nrf::config::{Config, HfclkSource};
use embassy_nrf::mode::Blocking;
use embassy_nrf::nvmc::Nvmc;
use embassy_nrf::rng::Rng;
use embassy_nrf::twim::{self, Twim};
use embassy_nrf::uarte::{self, Uarte};
use embassy_nrf::{Peri, bind_interrupts, peripherals};
use embedded_alloc::LlffHeap as Heap;

use crate::HEAP_BYTES;
use crate::cable::{Cable, Wire};

pub const SECTOR_BYTES: u32 = 4096;
/// The program has the first half of the flash, as `memory.x` says. The second half is for what the program writes: a device puts there its
/// log, its packets or its new version.
pub const WRITTEN_START: u32 = 512 * 1024;
pub const WRITTEN_SECTORS: u32 = 112;
/// And the last sectors are for the keys.
pub const KEYS_START: u32 = WRITTEN_START + WRITTEN_SECTORS * SECTOR_BYTES;

#[global_allocator]
static HEAP: Heap = Heap::empty();
static mut MEMORY: [MaybeUninit<u8>; HEAP_BYTES] = [MaybeUninit::uninit(); HEAP_BYTES];

bind_interrupts!(struct Interrupts {
    UARTE0 => uarte::InterruptHandler<peripherals::UARTE0>;
    TWISPI1 => twim::InterruptHandler<peripherals::TWISPI1>;
});

pub struct Chip {
    pub cable: Cable<SerialPort>,
    pub flash: RefCell<Nvmc<'static>>,
    pub random: Rng<'static, Blocking>,
    pub two_wires: TwoWires,
    pub radio: Peri<'static, peripherals::RADIO>,
}

/// Once, before anything else.
pub fn start() -> Chip {
    // SAFETY: nobody else has this memory, and the heap has it from here on.
    unsafe { HEAP.init(&raw mut MEMORY as usize, HEAP_BYTES) }
    let mut config = Config::default();
    config.hfclk_source = HfclkSource::ExternalXtal; // for the radio, that wants an exact clock
    let chip = embassy_nrf::init(config);
    let (receives, sends) = (chip.P0_08, chip.P0_06);
    // 115,200 bits a second.
    let port = Uarte::new(chip.UARTE0, receives, sends, Interrupts, uarte::Config::default());
    Chip {
        cable: Cable(SerialPort(port)),
        flash: RefCell::new(Nvmc::new(chip.NVMC)),
        random: Rng::new_blocking(chip.RNG),
        two_wires: TwoWires { port: chip.TWISPI1, data: chip.P0_26, clock: chip.P0_27 },
        radio: chip.RADIO,
    }
}

/// A device that nobody watches starts again: its keys are in the flash, and it goes on.
pub fn start_again() -> ! {
    SCB::sys_reset()
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    start_again()
}

pub struct SerialPort(Uarte<'static>);

impl Wire for SerialPort {
    type Error = uarte::Error;

    fn read(&mut self, bytes: &mut [u8]) -> Result<(), uarte::Error> {
        self.0.blocking_read(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), uarte::Error> {
        self.0.blocking_write(bytes)
    }
}

/// Where a chip such as an EEPROM is plugged.
pub struct TwoWires {
    port: Peri<'static, peripherals::TWISPI1>,
    data: Peri<'static, peripherals::P0_26>,
    clock: Peri<'static, peripherals::P0_27>,
}

impl TwoWires {
    /// `written` is a memory for what goes out: the chip sends from its RAM alone.
    pub fn start(self, written: &'static mut [u8]) -> Twim<'static> {
        Twim::new(self.port, Interrupts, self.data, self.clock, twim::Config::default(), written)
    }
}

/// The flash is in the memory of the processor: nothing is copied. Nobody may write in this part while these bytes are read.
pub fn in_place(start: u32, length: usize) -> &'static [u8] {
    // SAFETY: the flash is always there, and the callers write in it only once they have let these bytes go.
    unsafe { core::slice::from_raw_parts(start as *const u8, length) }
}
