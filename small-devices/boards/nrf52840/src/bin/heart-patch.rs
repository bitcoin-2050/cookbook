//! [heart-patch](../../../../heart-patch), on an nRF52840.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../heart-patch/device.rs"]
mod device;
#[path = "../../../../heart-patch/firmware.rs"]
mod firmware;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../shared/numbers.rs"]
mod numbers;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../../../../shared/sealed.rs"]
mod sealed;

use firmware::Places;

const HEAP_BYTES: usize = 98 * 1024;

#[cortex_m_rt::entry]
fn main() -> ! {
    let chip = chip::start();
    let places = Places {
        keys_start: chip::KEYS_START,
        packets_start: chip::WRITTEN_START,
        packets: chip::WRITTEN_SECTORS,
    };
    let _stopped = firmware::run(chip.cable, &chip.flash, &places);
    chip::start_again()
}
