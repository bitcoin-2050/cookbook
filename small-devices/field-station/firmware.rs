//! The station on a board. The computer plays its sensors and its radio, over the cable: put yours in their place.

use core::cell::RefCell;
use core::convert::Infallible;

use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{FieldStation, MESSAGES_PER_KEY};
use crate::numbers;
use crate::on_board::{Computer, Stopped};
use crate::sealed::Sealer;

/// Near the gateway. Your radio knows how long a message may be today.
const LARGEST_MESSAGE_BYTES: usize = 222;

/// `keys_start` is where the two sectors of its key start, in the flash.
pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    keys_start: u32,
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let (key, sectors) = computer.present_key(flash, keys_start, MESSAGES_PER_KEY)?;
    let mut station = FieldStation::new(Sealer::new(key, sectors));
    loop {
        match computer.asks()? {
            // Every minute.
            (Kind::Measure, content) => {
                for reading in numbers::from_bytes(&content).unwrap_or_default() {
                    station.add(reading);
                }
            }
            // Every hour.
            _ => station.send_waiting(LARGEST_MESSAGE_BYTES, |message| {
                computer.exchange(message).unwrap_or_default()
            })?,
        }
        computer.done(b"")?;
    }
}
