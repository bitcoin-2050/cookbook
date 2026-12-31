//! The collar on a board. The computer plays its GPS and its radio, over the cable: put yours in their place.

use core::cell::RefCell;
use core::convert::Infallible;

use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{Collar, MESSAGES_PER_KEY};
use crate::key_sectors::{KeySectors, SECTORS, read_pairing_key, write_alone};
use crate::numbers;
use crate::on_board::{Computer, Stopped, first_key};
use crate::sealed::{Direction, KEY_BYTES, Kept, Sealer};
use crate::session::Random;

/// `keys_start` is where three sectors start in the flash: two for the key of the days, and one for the key that speaks with the rangers.
/// `random` fills these bytes with the random generator of the chip.
pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    keys_start: u32,
    mut random: impl FnMut(&mut [u8]),
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let not_read = |_| Stopped("the flash is not read");
    let sessions_start = keys_start + SECTORS * F::ERASE_SIZE as u32;
    let (mut sectors, present) = KeySectors::open(flash, keys_start).map_err(not_read)?;
    let for_sessions = read_pairing_key(flash, sessions_start).map_err(not_read)?;
    let (key, for_sessions) = if let Some(both) = present.zip(for_sessions) {
        computer.starts_again()?;
        both
    } else {
        let pairing_key = computer.pair()?;
        let for_sessions = pairing_key.for_sessions().ok_or(Stopped("no key for the sessions"))?;
        let first = first_key(&pairing_key, Direction::FromDevice, MESSAGES_PER_KEY)?;
        write_alone(flash, sessions_start, for_sessions.bytes())?;
        sectors.write(&first)?;
        computer.done(b"")?;
        (first, for_sessions)
    };
    let mut collar = Collar::new(Sealer::new(key, sectors), for_sessions);
    // In yours, a clock that goes on when the sky is hidden, and that the GPS sets right.
    let mut minute = 0;
    loop {
        match computer.asks()? {
            // Every five minutes, a position, with its minute.
            (Kind::Measure, content) => {
                for fix in numbers::from_bytes(&content).unwrap_or_default() {
                    minute = fix[0];
                    collar.add(fix)?;
                }
            }
            // The radio heard something. To anybody but a ranger, the collar says nothing.
            (_, message) => {
                let mut bytes = [0; KEY_BYTES];
                random(&mut bytes);
                let bytes = Random::new(bytes).map_err(|_| Stopped("no random bytes"))?;
                if let Ok(answer) = collar.hear(&message, minute, &bytes) {
                    let _nothing = computer.exchange(&answer)?;
                }
            }
        }
        computer.done(b"")?;
    }
}
