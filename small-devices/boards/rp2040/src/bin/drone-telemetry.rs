//! [drone-telemetry](../../../../drone-telemetry), on an RP2040.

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
    let chip = chip::start();
    let air = on_board::ByCable;
    let _stopped = firmware::run(chip.cable, air, &chip.flash, chip::KEYS_START, chip::random);
    chip::start_again()
}
