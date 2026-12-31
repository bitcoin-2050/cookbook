//! [rescue-messages](../../../../rescue-messages), on an nRF52840 and over its own radio. The computer plays the keyboard and the screen.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../rescue-messages/device.rs"]
mod device;
#[path = "../../../../rescue-messages/firmware.rs"]
mod firmware;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../rescue-messages/listener.rs"]
mod listener;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../radio.rs"]
mod radio;
#[path = "../../../../shared/sealed.rs"]
mod sealed;

use radio::Radio;

const HEAP_BYTES: usize = 98 * 1024;

#[cortex_m_rt::entry]
fn main() -> ! {
    let chip = chip::start();
    let air = Radio::new(chip.radio);
    let _stopped = firmware::run(chip.cable, air, &chip.flash, chip::KEYS_START);
    chip::start_again()
}
