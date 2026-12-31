//! [ship-report](../../../../ship-report), on an nRF52840.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../ship-report/device.rs"]
mod device;
#[path = "../../../../ship-report/firmware.rs"]
mod firmware;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../shared/numbers.rs"]
mod numbers;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../../../../shared/sealed.rs"]
mod sealed;

const HEAP_BYTES: usize = 60 * 1024;

#[cortex_m_rt::entry]
fn main() -> ! {
    let chip = chip::start();
    let _stopped = firmware::run(chip.cable, &chip.flash, chip::KEYS_START);
    chip::start_again()
}
