//! The meter on a board. The computer plays the house and the modem, over the cable: put yours in their place.

use core::cell::RefCell;
use core::convert::Infallible;

use alloc::vec::Vec;
use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{MESSAGES_PER_KEY, Meter, NotClosed};
use crate::numbers;
use crate::on_board::{Computer, Stopped};
use crate::sealed::Sealer;

/// `keys_start` is where the two sectors of its key start, in the flash.
pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    keys_start: u32,
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let (key, sectors) = computer.present_key(flash, keys_start, MESSAGES_PER_KEY)?;
    let mut meter = Meter::new(Sealer::new(key, sectors));
    loop {
        match computer.asks()? {
            // On the first of the month: its number, the two indexes, then the quarters of an hour.
            (Kind::Measure, content) => {
                let numbers = numbers::large_from_bytes(&content).unwrap_or_default();
                if let Some(([month, first_index, last_index], quarters)) =
                    numbers.split_first_chunk()
                {
                    let month = u16::try_from(*month).unwrap_or_default();
                    let quarters: Vec<i32> =
                        quarters.iter().map(|quarter| *quarter as i32).collect();
                    let closed = meter.close_month(month, *first_index, *last_index, &quarters);
                    closed.map_err(|reason| {
                        Stopped(match reason {
                            NotClosed::TooLong => "the report is too long",
                            NotClosed::DoesNotAddUp(_) => "the quarters do not add up",
                        })
                    })?;
                }
            }
            // Then every hour, until the server has everything. The computer cuts the line now and then.
            _ => {
                meter.send(|piece| computer.exchange(piece).unwrap_or_default())?;
            }
        }
        computer.done(b"")?;
    }
}
