//! [glucose-meter](../../../../glucose-meter), on an nRF52840.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../glucose-meter/device.rs"]
mod device;
#[path = "../../../../glucose-meter/firmware.rs"]
mod firmware;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../shared/numbers.rs"]
mod numbers;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../../../../shared/sealed.rs"]
mod sealed;

use firmware::Eeprom;
use static_cell::ConstStaticCell;

const HEAP_BYTES: usize = 84 * 1024;
/// A place, and the byte that goes there.
static WRITTEN: ConstStaticCell<[u8; 3]> = ConstStaticCell::new([0; 3]);

#[cortex_m_rt::entry]
fn main() -> ! {
    let chip = chip::start();
    let eeprom = Eeprom(chip.two_wires.start(WRITTEN.take()));
    let _stopped = firmware::run(chip.cable, &chip.flash, chip::KEYS_START, eeprom);
    chip::start_again()
}
