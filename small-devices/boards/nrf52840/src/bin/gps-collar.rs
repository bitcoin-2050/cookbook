//! [gps-collar](../../../../gps-collar), on an nRF52840.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../gps-collar/device.rs"]
mod device;
#[path = "../../../../gps-collar/firmware.rs"]
mod firmware;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../shared/numbers.rs"]
mod numbers;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../../../../shared/sealed.rs"]
mod sealed;
#[path = "../../../../shared/session.rs"]
mod session;

const HEAP_BYTES: usize = 98 * 1024;

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut chip = chip::start();
    let random = |bytes: &mut [u8]| chip.random.blocking_fill_bytes(bytes);
    let _stopped = firmware::run(chip.cable, &chip.flash, chip::KEYS_START, random);
    chip::start_again()
}
