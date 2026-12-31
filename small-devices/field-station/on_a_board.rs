//! The day of `main.rs` and another one, with the station on a board at the end of a cable. A second station, on your computer, has the same key and
//! measures the same: both must say the same, to the last byte.

use std::collections::BTreeSet;
use std::error::Error;

use crate::board::{Board, Exchanges, Restarted};
use crate::cable::Kind;
use crate::command::Told;
use crate::device::Reading;
use crate::numbers;
use crate::sealed::{ADDED_BYTES, number_of};
use crate::simulated::{Flash, pairing_key};
use crate::station::Field;
use crate::{LARGEST_MESSAGE_BYTES, MINUTES, STORM, day_of_readings, paired};

/// The second day, the gateway is out until the last hour: the station keeps all that it can hold.
const OUT: std::ops::Range<i32> = MINUTES..2 * MINUTES - 60;

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn two_days(port: &str) -> Told {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let (mut twin, mut field) = paired(&key)?;
    let mut measured = day_of_readings(1);
    let next_day: Vec<Reading> = measured.iter().map(|reading| later(reading, MINUTES)).collect();
    measured.extend(next_day);
    let mut radio = Exchanges::default();
    let mut said_by_the_twin = 0;
    // An hour of nothing at the end, for the readings that did not fit.
    for hour in measured.chunks(60).chain([[].as_slice()]) {
        for reading in hour {
            board.ask(Kind::Measure, &numbers::to_bytes(&[*reading]), |_| None)?;
            twin.add(*reading);
        }
        let is_silent =
            |reading: &Reading| STORM.contains(&reading[0]) || OUT.contains(&reading[0]);
        let has_a_gateway = !hour.iter().any(is_silent);
        board.ask(Kind::Do, b"", |message| {
            let answer = if has_a_gateway { field.receive(message).ok() } else { None };
            radio.add(message, answer)
        })?;
        let mut difference = Ok(());
        twin.send_waiting(LARGEST_MESSAGE_BYTES, |message| {
            said_by_the_twin += 1;
            radio.again(said_by_the_twin - 1, message).unwrap_or_else(|reason| {
                difference = Err(reason);
                None
            })
        })?;
        difference?;
    }
    if !field.readings().eq(&measured) || said_by_the_twin != radio.said.len() {
        return Err("the server has other readings than the board".into());
    }
    let messages = radio.said.len();
    Ok(vec![
        format!("{} readings went through the board", measured.len()),
        format!("{messages} messages, {} bytes each, sealed", radio.bytes() / messages),
        "a station on the computer says the same, to the last byte".to_owned(),
        format!("holes on the server: {}", field.holes(1).len()),
    ])
}

fn later(reading: &Reading, minutes: i32) -> Reading {
    let mut later = *reading;
    later[0] += minutes;
    later
}

/// The same station, whose power is cut again and again: press its reset button as often as you like. No number may be used twice, and the
/// server must go on understanding.
pub fn cuts(port: &str, hours: i32) -> Told {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let mut restarts = 0;
    let (_, mut field) = paired(&key)?;
    let mut heard = Heard::default();
    for hour in 0..hours {
        let day = day_of_readings(1);
        let readings: Vec<Reading> =
            day.iter().take(60).map(|reading| later(reading, hour * 60)).collect();
        // What waited in the memory of the station goes with the power: this hour starts again.
        while let Err(error) = an_hour(&mut board, &mut field, &readings, &mut heard) {
            if !error.is::<Restarted>() {
                return Err(error);
            }
            restarts += 1;
            board.greet()?;
            if !board.has_a_key {
                return Err("the board lost its key".into());
            }
        }
    }
    // A reading that was in the cable when the power went comes to the board after it, and once more with its hour: it is there twice.
    let minutes: BTreeSet<i32> = field.readings().map(|reading| reading[0]).collect();
    let missing = (0..hours * 60).filter(|minute| !minutes.contains(minute)).count();
    if missing > 0 {
        return Err(format!("{missing} readings are missing on the server").into());
    }
    Ok(vec![
        format!("{hours} hours, and the power was cut {restarts} times"),
        format!("{} messages, {} numbers, none of them twice", heard.messages, heard.numbers.len()),
        "the server opened each message".to_owned(),
    ])
}

#[derive(Default)]
struct Heard {
    messages: usize,
    last: Vec<u8>,
    numbers: BTreeSet<u32>,
}

/// One hour of readings, until the server has them all.
fn an_hour(
    board: &mut Board,
    field: &mut Field<Flash>,
    readings: &[Reading],
    heard: &mut Heard,
) -> Result<(), Box<dyn Error>> {
    for reading in readings {
        board.ask(Kind::Measure, &numbers::to_bytes(&[*reading]), |_| None)?;
    }
    // Two messages at most: an hour does not always fit in one.
    for _ in 0..2 {
        let mut refused = None;
        board.ask(Kind::Do, b"", |message| {
            // The same message again is no new one: its answer was lost.
            if message != heard.last {
                let is_new = number_of(message).is_ok_and(|number| heard.numbers.insert(number));
                heard.messages += 1;
                heard.last = message.to_vec();
                if !is_new || message.len() < ADDED_BYTES {
                    refused = Some("the station used a number twice".to_owned());
                }
            }
            let answer = field.receive(message);
            answer.map_err(|error| refused = Some(format!("the server says: {error}"))).ok()
        })?;
        if let Some(reason) = refused {
            return Err(reason.into());
        }
    }
    Ok(())
}
