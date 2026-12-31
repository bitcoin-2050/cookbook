//! Sends the readings of a station in a field by LoRa, one message an hour, over a gateway that is out for a while.
//!
//! `field-station`: one day, with a storm, and a stranger near the field
//! `field-station air <minutes>`: how long a day is on the air at each speed of LoRa, with so many minutes between two readings
//! `field-station board <port>`: the same day, with the station on a board at the end of a cable
//! `field-station cuts <port>`: hundreds of hours on this board, while its power is cut again and again
//! `field-station <key> <messages>`: the same, with a new key and the messages in two files, for station.py

extern crate alloc;

use std::error::Error;
use std::fmt::Write;
use std::path::Path;
use std::process::ExitCode;

mod air;
#[path = "../shared/board.rs"]
mod board;
#[path = "../shared/cable.rs"]
mod cable;
#[path = "../shared/command.rs"]
mod command;
mod device;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/numbers.rs"]
mod numbers;
mod on_a_board;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/simulated.rs"]
mod simulated;
mod station;

use command::{Told, refuse_if_there, run, write_new};
use device::{FieldStation, MESSAGES_PER_KEY, Reading};
use key_files::new_key;
use sealed::{Archive, Direction, PairingKey, Sealer};
use simulated::{Flash, Simulated, pairing_key};
use station::{Field, Readings};

const MINUTES: i32 = 24 * 60;
/// What LoRaWAN takes in Europe near a gateway. Far from it, the radio asks for 51.
const LARGEST_MESSAGE_BYTES: usize = 222;
/// On a board whose power is cut again and again.
const HOURS_WITH_CUTS: i32 = 300;
/// The gateway has no power from six to nine in the evening.
const STORM: std::ops::Range<i32> = 18 * 60..21 * 60;

fn main() -> ExitCode {
    run(|words| match words {
        [] => Ok(one_day(&pairing_key()?)?.told),
        ["air", minutes] => air::a_day(minutes),
        ["board", port] => on_a_board::two_days(port),
        ["cuts", port] => on_a_board::cuts(port, HOURS_WITH_CUTS),
        [key, messages] => {
            refuse_if_there(messages)?;
            let day = one_day(&new_key(Path::new(key))?)?;
            let lines: Vec<String> = day.came.iter().map(|message| hexadecimal(message)).collect();
            write_new(messages, (lines.join("\n") + "\n").as_bytes())?;
            Ok(day.told)
        }
        _ => Err(
            "usage: field-station [air <minutes> | board <port> | cuts <port> | <key> <messages>]"
                .into(),
        ),
    })
}

struct Day {
    told: Vec<String>,
    /// The messages that reached the server, in order.
    came: Vec<Vec<u8>>,
}

/// The station and the server, that received the same key by cable.
fn paired(key: &PairingKey) -> Result<(FieldStation<Flash>, Field<Flash>), Box<dyn Error>> {
    let start = || key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key");
    let flash = Flash::new(start()?);
    let station = FieldStation::new(Sealer::new(flash.saved(), flash));
    Ok((station, Field::new(start()?, Flash::new(start()?), Readings::new())))
}

fn one_day(key: &PairingKey) -> Result<Day, Box<dyn Error>> {
    let measured = day_of_readings(1);
    let (mut station, mut field) = paired(key)?;
    let (mut came, mut sent, mut sent_bytes, mut false_answers) = (Vec::new(), 0, 0, 0);
    // In the memory here, and a table with you.
    let mut database = Readings::new();
    let mut write = |new: &Readings| {
        database.extend(new);
        Ok(())
    };

    for reading in &measured {
        let minute = reading[0];
        station.add(*reading);
        if minute % 60 != 59 {
            continue;
        }
        station.send_waiting(LARGEST_MESSAGE_BYTES, |message| {
            sent += 1;
            sent_bytes += message.len();
            if STORM.contains(&minute) {
                // The gateway is silent, and a stranger says "received" in its place, to make the station forget.
                false_answers += 1;
                return Some(vec![0; 16]);
            }
            let answer = field.receive_in_database(message, &mut write).ok();
            came.push(message.to_vec());
            // At ten in the morning the message comes, and the answer is lost: the station sends it again.
            answer.filter(|_| minute / 60 != 10)
        })?;
    }
    // The last readings of the day, that did not fit.
    station.send_waiting(LARGEST_MESSAGE_BYTES, |message| {
        let answer = field.receive_in_database(message, &mut write).ok();
        came.push(message.to_vec());
        answer
    })?;

    if !database.values().eq(&measured) {
        return Err("the server has other readings than the station".into());
    }
    let mut told = vec![
        format!("{} readings of 7 numbers: {} bytes", measured.len(), measured.len() * 7 * 2),
        format!("{sent} messages, {} bytes each, sealed", sent_bytes / sent),
        format!("holes on the server: {}", field.holes(1).len()),
    ];
    if let Some([minute, moisture, _, air, ..]) = field.readings().last() {
        let (hour, minute) = (minute / 60, minute % 60);
        let (moisture, tenth) = (moisture / 10, moisture % 10);
        let (air, hundredths) = (air / 100, air % 100);
        told.push(format!(
            "at {hour}:{minute}, soil {moisture}.{tenth} %, air {air}.{hundredths:02} °C"
        ));
    }
    told.push(String::new());
    told.push(format!(
        "a stranger said \"received\" {false_answers} times: the station kept its readings"
    ));
    told.extend(a_stranger_tries(&came, &station, &mut field)?);
    Ok(Day { told, came })
}

/// Somebody near the field, who recorded every message, and wants the server to see frost where there is none.
fn a_stranger_tries(
    came: &[Vec<u8>],
    station: &FieldStation<Flash>,
    field: &mut Field<Flash>,
) -> Told {
    let verdict = |received: Result<Vec<u8>, Box<dyn Error>>| match received {
        Ok(_) => "taken".to_owned(),
        Err(refusal) => format!("refused, {refusal}"),
    };
    let recorded = came.first().ok_or("no message came")?;
    let (mut false_station, mut other_field) = paired(&pairing_key()?)?;
    let mut told =
        vec![format!("a stranger reads a message: {}", verdict(other_field.receive(recorded)))];
    told.push(format!("they send it again: {}", verdict(field.receive(recorded))));

    false_station.add([MINUTES, 312, 1_420, -300, 640, 101_325, 3_920]);
    let mut false_message = Vec::new();
    false_station.send_waiting(LARGEST_MESSAGE_BYTES, |message| {
        false_message = message.to_vec();
        None
    })?;
    // They give it the number that the server expects next.
    false_message[..4].copy_from_slice(&(came.len() as u32 + 10).to_be_bytes());
    told.push(format!(
        "they send a frost of their own: {}",
        verdict(field.receive(&false_message))
    ));
    let mut thief = Archive::new(station.memory().clone());
    let opened = came.iter().filter(|message| thief.open(message).is_ok()).count();
    told.push(format!(
        "they steal the station, and read its memory: it opens {opened} of its messages"
    ));
    Ok(told)
}

fn hexadecimal(message: &[u8]) -> String {
    let mut text = String::new();
    for byte in message {
        // Writing in a String never fails.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The soil dries slowly, and the air is warm in the afternoon.
fn day_of_readings(seed: u64) -> Vec<Reading> {
    let mut noise = Simulated::new(seed);
    let (mut humidity, mut pressure) = (640, 101_325);
    (0..MINUTES)
        .map(|minute| {
            let sun =
                (f64::from(minute - 9 * 60) / f64::from(MINUTES) * std::f64::consts::TAU).sin();
            humidity += noise.noise(1);
            pressure += noise.noise(2);
            [
                minute,
                312 - minute / 40 + noise.noise(1),
                1_420 + (60.0 * sun) as i32 + noise.noise(1),
                1_890 + (520.0 * sun) as i32 + noise.noise(3),
                humidity,
                pressure,
                3_920 - minute / 200 + noise.noise(2),
            ]
        })
        .collect()
}

#[cfg(test)]
#[path = "../shared/board_in_a_thread.rs"]
mod board_in_a_thread;
#[cfg(test)]
#[path = "../shared/cable_tests.rs"]
mod cable_tests;
#[cfg(test)]
#[path = "../shared/cut_flash.rs"]
mod cut_flash;
#[cfg(test)]
mod firmware;
#[cfg(test)]
#[path = "../shared/key_sectors.rs"]
mod key_sectors;
#[cfg(test)]
#[path = "../shared/key_sectors_tests.rs"]
mod key_sectors_tests;
#[cfg(test)]
#[path = "../shared/on_board.rs"]
mod on_board;
#[cfg(test)]
mod tests;
