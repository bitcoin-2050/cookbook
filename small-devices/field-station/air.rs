//! How long the messages of a station are on the air, near its gateway and far from it. The law counts this time.

use std::error::Error;

use crate::command::{Told, counted};
use crate::device::Reading;
use crate::simulated::pairing_key;
use crate::{day_of_readings, paired};

/// The speeds of LoRa, from the one of a station near its gateway to the slowest, that goes the furthest: the spreading factor, and the longest
/// message that LoRaWAN takes with it in Europe.
const SPEEDS: [(u32, usize); 6] = [(7, 222), (8, 222), (9, 115), (10, 51), (11, 51), (12, 51)];
const HOURS_A_DAY: f64 = 24.0;
/// 1 % of an hour, on most channels of Europe (ETSI EN 300 220-2).
const ALLOWED_SECONDS: f64 = 36.0;
/// What LoRaWAN puts around a message: who speaks, its number, its check.
const AROUND_BYTES: usize = 13;

/// What a day takes at each speed, with a reading every so many minutes.
pub fn a_day(minutes: &str) -> Told {
    let minutes: usize = minutes
        .parse()
        .ok()
        .filter(|minutes| (1..=60).contains(minutes))
        .ok_or(format!("{minutes}: give the minutes between two readings, from 1 to 60"))?;
    let readings: Vec<Reading> = day_of_readings(1).into_iter().step_by(minutes).collect();
    let mut told = vec![format!("{} a day", counted(readings.len(), "reading"))];
    for (spreading_factor, largest) in SPEEDS {
        let lengths = lengths_of_a_day(&readings, largest)?;
        let seconds: f64 =
            lengths.iter().map(|length| seconds_on_the_air(spreading_factor, *length)).sum();
        let seconds = seconds / HOURS_A_DAY;
        let messages = counted(lengths.len(), "message");
        let mut line = format!(
            "SF{spreading_factor}, {largest} bytes at most: {messages}, {seconds:.1} s an hour on the air"
        );
        if seconds > ALLOWED_SECONDS {
            line += ", more than the 36 of the law";
        }
        told.push(line);
    }
    Ok(told)
}

/// The messages that leave in a day, one hour after the other, with a gateway that hears everything.
fn lengths_of_a_day(readings: &[Reading], largest: usize) -> Result<Vec<usize>, Box<dyn Error>> {
    let (mut station, mut field) = paired(&pairing_key()?)?;
    let mut lengths = Vec::new();
    for hour in readings.chunk_by(|one, next| one[0] / 60 == next[0] / 60) {
        for reading in hour {
            station.add(*reading);
        }
        station.send_waiting(largest, |message| {
            lengths.push(message.len());
            field.receive(message).ok()
        })?;
    }
    Ok(lengths)
}

/// The formula of the makers of the radio (SX1276, 4.1.1.7), with 125 kHz and the settings of LoRaWAN: eight symbols in front, a header, a
/// check, and one bit more for four.
pub fn seconds_on_the_air(spreading_factor: u32, message_bytes: usize) -> f64 {
    let factor = f64::from(spreading_factor);
    let symbol_seconds = factor.exp2() / 125_000.0;
    // The slow ones leave out the two bits that a clock that drifts would damage.
    let left_out = if spreading_factor >= 11 { 2.0 } else { 0.0 };
    let bits = 8.0 * (AROUND_BYTES + message_bytes) as f64 + 28.0 + 16.0 - 4.0 * factor;
    let symbols = 8.0 + (bits / (4.0 * (factor - left_out))).ceil().max(0.0) * 5.0;
    (8.0 + 4.25 + symbols) * symbol_seconds
}
