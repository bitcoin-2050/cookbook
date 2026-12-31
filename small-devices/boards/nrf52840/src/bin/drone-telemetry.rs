//! [drone-telemetry](../../../../drone-telemetry), on an nRF52840.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../drone-telemetry/device.rs"]
mod device;
#[path = "../../../../drone-telemetry/firmware.rs"]
mod firmware;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../../../../shared/sealed.rs"]
mod sealed;
#[path = "../../../../shared/session.rs"]
mod session;

const HEAP_BYTES: usize = 76 * 1024;

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut chip = chip::start();
    let random = |bytes: &mut [u8]| chip.random.blocking_fill_bytes(bytes);
    let _stopped =
        firmware::run(chip.cable, on_board::ByCable, &chip.flash, chip::KEYS_START, random);
    chip::start_again()
}
