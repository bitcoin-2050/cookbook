//! The box of the ship on a board. The computer plays its sensors and its modem, over the cable: put yours in their place.

use core::cell::RefCell;
use core::convert::Infallible;

use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{MESSAGES_PER_KEY, Reporter, Waiting};
use crate::numbers;
use crate::on_board::{Computer, Stopped};
use crate::sealed::Sealer;

/// What the computer asks when the report must leave now.
pub const ALARM: &[u8] = b"alarm";

/// `keys_start` is where the two sectors of its key start, in the flash.
pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    keys_start: u32,
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let (key, sectors) = computer.present_key(flash, keys_start, MESSAGES_PER_KEY)?;
    // Your board has a chip for what waits? Read it here, and write `reporter.waiting()` there each time that it changes.
    let mut reporter = Reporter::new(Sealer::new(key, sectors), Waiting::default());
    loop {
        match computer.asks()? {
            // Every ten minutes.
            (Kind::Measure, content) => {
                for report in numbers::from_bytes(&content).unwrap_or_default() {
                    reporter.add(report)?;
                }
            }
            (_, asked) => {
                if asked == ALARM {
                    reporter.close_message()?;
                }
                // The modem sees a satellite, and says something when the message went.
                reporter
                    .send(|message| computer.exchange(message).is_ok_and(|went| went.is_some()));
            }
        }
        computer.done(b"")?;
    }
}
