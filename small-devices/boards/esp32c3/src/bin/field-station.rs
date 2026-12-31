//! [field-station](../../../../field-station), on an ESP32-C3.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../field-station/device.rs"]
mod device;
#[path = "../../../../field-station/firmware.rs"]
mod firmware;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../shared/numbers.rs"]
mod numbers;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../../../../shared/sealed.rs"]
mod sealed;

const HEAP_BYTES: usize = 78 * 1024;

#[esp_hal::main]
fn main() -> ! {
    if let Ok(chip) = chip::start() {
        let _stopped = firmware::run(chip.cable, &chip.flash, chip::KEYS_START);
    }
    chip::start_again()
}
