//! The drone on a board. The computer plays its autopilot and its radio, over the cable: put yours in their place.

use core::cell::RefCell;
use core::convert::Infallible;

use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;
use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{Drone, Heard, Ignored};
use crate::on_board::{Air, Computer, Stopped};
use crate::sealed::KEY_BYTES;
use crate::session::{NotSaid, Random};

pub const DRONE: u8 = 1;
/// The ground has the same file: `drone-telemetry learn` makes it.
pub const DICTIONARY: &[u8] = include_bytes!("flight.dictionary");
/// What the drone says when it did not agree on a key with the ground.
pub const ON_THE_GRASS: &[u8] = b"the ground did not answer yet";

/// `key_start` is where the sector of its key starts, in the flash. `random` fills these bytes with the random generator of the chip.
pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    mut air: impl Air,
    flash: &RefCell<F>,
    key_start: u32,
    mut random: impl FnMut(&mut [u8]),
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let key = computer.pairing_key(flash, key_start)?;
    let drone = Drone::new(DRONE, key, DICTIONARY);
    let mut drone = drone.map_err(|_| Stopped("this is no dictionary"))?;
    let mut call = None;
    let mut now = Duration::ZERO;
    let mut is_ready = false;
    loop {
        let heard = match computer.asks()? {
            // Ten times a second, a message of the autopilot, behind the time of its clock: milliseconds, on four bytes.
            (Kind::Measure, content) => {
                let (time, message) = content.split_first_chunk().unwrap_or((&[0; 4], b""));
                now = Duration::from_millis(u32::from_be_bytes(*time).into());
                match drone.say(message) {
                    Ok(packet) => air.exchange(&mut computer, &packet)?,
                    Err(NotSaid::NoSession) => {
                        computer.done(ON_THE_GRASS)?;
                        continue;
                    }
                    Err(NotSaid::KeyWornOut) => {
                        return Err(Stopped("no message can be sealed any more"));
                    }
                }
            }
            // The radio heard a packet.
            (Kind::Radio, packet) => Vec::from([packet]),
            // Before the flight: calls the ground, with the same call until it answers.
            _ => {
                let packet = if let Some(packet) = call.take() {
                    packet
                } else {
                    let mut bytes = [0; KEY_BYTES];
                    random(&mut bytes);
                    let bytes = Random::new(bytes).map_err(|_| Stopped("no random bytes"))?;
                    drone.call(bytes).ok_or(Stopped("the drone cannot call"))?
                };
                air.exchange(&mut computer, call.insert(packet))?
            }
        };
        let mut told = Vec::new();
        for packet in &heard {
            let heard = drone.hear(packet, now);
            if heard == Ok(Heard::Answered) {
                (call, is_ready) = (None, false); // the next call is for another flight
            }
            // The ground says every second that it is there. The computer wants to know it once.
            let is_known = heard == Ok(Heard::Ready) && core::mem::replace(&mut is_ready, true);
            if !is_known {
                told.push(told_of(&heard));
            }
        }
        computer.done(told.join("\n").as_bytes())?;
    }
}

/// In yours, this is where the autopilot gets the order.
pub fn told_of(heard: &Result<Heard, Ignored>) -> String {
    match heard {
        Ok(Heard::Answered) => String::from("answered"),
        Ok(Heard::Ready) => String::from("ready"),
        Ok(Heard::Order(order)) => alloc::format!("obeyed, {order:?}"),
        Err(Ignored::Refused(refusal)) => alloc::format!("refused, {refusal}"),
        Err(Ignored::TooLate) => String::from("refused, too late"),
        Err(Ignored::ForAnotherDrone) => String::from("for another drone"),
        Err(Ignored::Unknown) => String::from("an order that this drone does not know"),
    }
}
