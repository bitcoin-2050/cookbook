//! [drone-telemetry](../../../../drone-telemetry), on an nRF52840 and over its own radio. The computer plays the autopilot alone.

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
#[path = "../radio.rs"]
mod radio;
#[path = "../../../../shared/sealed.rs"]
mod sealed;
#[path = "../../../../shared/session.rs"]
mod session;

use radio::Radio;

const HEAP_BYTES: usize = 80 * 1024;

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut chip = chip::start();
    let random = |bytes: &mut [u8]| chip.random.blocking_fill_bytes(bytes);
    let air = Radio::new(chip.radio);
    let _stopped = firmware::run(chip.cable, air, &chip.flash, chip::KEYS_START, random);
    chip::start_again()
}
