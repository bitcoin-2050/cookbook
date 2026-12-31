//! [firmware-update](../../../../firmware-update), on an nRF52840.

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
/// Where the version that runs is written, with its length in front. In yours, it is the program itself.
const RUNNING_START: u32 = 224 * 1024;
const RUNNING_HEADER_BYTES: usize = 4;
const LONGEST_RUNNING_BYTES: usize = 288 * 1024 - RUNNING_HEADER_BYTES;
/// The marks come between the next version and the keys.
const MARKS_START: u32 = chip::KEYS_START - chip::SECTOR_BYTES;

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut chip = chip::start();
    let random = |bytes: &mut [u8]| chip.random.blocking_fill_bytes(bytes);
    let spare = SpareHalf {
        flash: &chip.flash,
        start: chip::WRITTEN_START,
        length: (MARKS_START - chip::WRITTEN_START) as usize,
        marks_start: MARKS_START,
        in_place: chip::in_place,
    };
    let length = chip::in_place(RUNNING_START, RUNNING_HEADER_BYTES);
    let length = length.try_into().map_or(0, u32::from_be_bytes) as usize;
    let running_start = RUNNING_START + RUNNING_HEADER_BYTES as u32;
    let running = chip::in_place(running_start, length.min(LONGEST_RUNNING_BYTES));
    if let Ok(public_key) = PublicKey::from_bytes(firmware::PUBLIC_KEY) {
        let halves = Halves { running, spare, public_key, says: "a leak in the cellar" };
        // This chip has no loader of its own that chooses between two halves: take one, `embassy-boot-nrf` for example.
        let starts = || ();
        let key_start = chip::KEYS_START;
        let _stopped = firmware::run(chip.cable, &chip.flash, key_start, halves, random, starts);
    }
    chip::start_again()
}
