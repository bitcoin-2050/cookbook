//! [firmware-update](../../../../firmware-update), on an ESP32-C3.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../../shared/cable.rs"]
mod cable;
#[path = "../chip.rs"]
mod chip;
#[path = "../../../../firmware-update/device.rs"]
mod device;
#[path = "../../../../firmware-update/firmware.rs"]
mod firmware;
#[path = "../../../../shared/key_sectors.rs"]
mod key_sectors;
#[path = "../../../../shared/on_board.rs"]
mod on_board;
#[path = "../../../../shared/sealed.rs"]
mod sealed;
#[path = "../../../../shared/session.rs"]
mod session;

use bitcoin2050_shrincs::PublicKey;
use firmware::{Halves, SpareHalf};

const HEAP_BYTES: usize = 72 * 1024;
/// What changed between the two versions, for you to see which one runs.
#[cfg(not(feature = "next-version"))]
const SAYS: &str = "a leak in the cellar";
#[cfg(feature = "next-version")]
const SAYS: &str = "no leak: the pump was running";

#[esp_hal::main]
fn main() -> ! {
    if let Ok(chip) = chip::start()
        && let Ok(public_key) = PublicKey::from_bytes(firmware::PUBLIC_KEY)
    {
        let random = |bytes: &mut [u8]| chip.random.read(bytes);
        let (running, spare) =
            (chip.flash.borrow().running_start(), chip.flash.borrow().spare_start());
        let halves = Halves {
            running: chip::in_place(running, chip::HALF_BYTES),
            spare: SpareHalf {
                flash: &chip.flash,
                start: spare,
                length: chip::HALF_BYTES,
                marks_start: chip::MARKS_START,
                in_place: chip::in_place,
            },
            public_key,
            says: SAYS,
        };
        let starts = || {
            if chip.flash.borrow_mut().choose_the_spare().is_ok() {
                chip::start_again();
            }
        };
        let _stopped =
            firmware::run(chip.cable, &chip.flash, chip::KEYS_START, halves, random, starts);
    }
    chip::start_again()
}
