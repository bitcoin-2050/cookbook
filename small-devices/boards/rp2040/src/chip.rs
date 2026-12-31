//! What the programs take from an RP2040, on a Raspberry Pi Pico: a memory to work in, the serial port of the cable, random bytes, and the
//! flash.

use core::cell::RefCell;
use core::mem::MaybeUninit;
use core::panic::PanicInfo;

use cortex_m::peripheral::SCB;
use embassy_rp::Peri;
use embassy_rp::clocks::RoscRng;
use embassy_rp::flash::{Blocking, Flash};
use embassy_rp::peripherals::FLASH;
use embassy_rp::uart::{self, Uart};
use embedded_alloc::LlffHeap as Heap;
use sha2::{Digest, Sha256};

use crate::HEAP_BYTES;
use crate::cable::{Cable, Wire};

const FLASH_BYTES: usize = 2 * 1024 * 1024;
/// The first half is for the program, as `memory.x` says. The places are counted from the start of the flash.
pub const KEYS_START: u32 = 1024 * 1024;

#[global_allocator]
static HEAP: Heap = Heap::empty();
static mut MEMORY: [MaybeUninit<u8>; HEAP_BYTES] = [MaybeUninit::uninit(); HEAP_BYTES];

pub type ChipFlash = Flash<'static, FLASH, Blocking, FLASH_BYTES>;

pub struct Chip {
    pub cable: Cable<SerialPort>,
    pub flash: RefCell<ChipFlash>,
}

/// Once, before anything else.
pub fn start() -> Chip {
    // SAFETY: nobody else has this memory, and the heap has it from here on.
    unsafe { HEAP.init(&raw mut MEMORY as usize, HEAP_BYTES) }
    let chip = embassy_rp::init(embassy_rp::config::Config::default());
    // The first two pins of the Pico. The speed is 115,200 bits a second.
    let (sends, receives) = (chip.PIN_0, chip.PIN_1);
    let port = Uart::new_blocking(chip.UART0, sends, receives, uart::Config::default());
    let flash: Peri<'static, FLASH> = chip.FLASH;
    Chip { cable: Cable(SerialPort(port)), flash: RefCell::new(Flash::new_blocking(flash)) }
}

/// A device that nobody watches starts again: its keys are in the flash, and it goes on.
pub fn start_again() -> ! {
    SCB::sys_reset()
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    start_again()
}

/// This chip has no random generator, but an oscillator whose noise gives bits that are not quite random, one by one. A kilobyte of them, through
/// SHA-256, makes 32 good bytes.
pub fn random(bytes: &mut [u8]) {
    for part in bytes.chunks_mut(32) {
        let mut noise = [0; 1024];
        RoscRng.fill_bytes(&mut noise);
        part.copy_from_slice(&Sha256::digest(noise)[..part.len()]);
    }
}

pub struct SerialPort(Uart<'static, uart::Blocking>);

impl Wire for SerialPort {
    type Error = uart::Error;

    fn read(&mut self, bytes: &mut [u8]) -> Result<(), uart::Error> {
        self.0.blocking_read(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), uart::Error> {
        self.0.blocking_write(bytes)
    }
}
