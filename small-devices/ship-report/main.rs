//! Sends the position of a ship and the weather around it by satellite, where each message is paid for.
//!
//! `ship-report`: one week at sea, and a pirate who reads the mail of the office
//! `ship-report files <folder>`: a day, when the box is an ordinary computer whose power is cut, with its key and what waits in files
//! `ship-report board <port>`: the same, with the box of the ship on a board at the end of a cable

extern crate alloc;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

mod aboard;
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
mod office;
mod on_a_board;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/simulated.rs"]
mod simulated;

use aboard::Aboard;
use command::{Told, refuse_if_there, run};
use device::{LARGEST_MESSAGE_BYTES, MESSAGES_PER_KEY, Report, Reporter, Waiting};
use key_files::{make_folder, new_key};
use office::{Came, Messages, Voyage};
use sealed::{Archive, Direction, PairingKey, Sealer};
use simulated::{Flash, Simulated, pairing_key};

const DAYS: usize = 7;
const REPORTS_PER_DAY: usize = 144; // one every ten minutes
const ALARM_MINUTE: i32 = 5 * 24 * 60;
/// What a program that sends the numbers as they are puts in a report: four for the minute, the latitude and the longitude, two
/// for each of the others.
const PLAIN_REPORT_BYTES: usize = 3 * 4 + 4 * 2;
/// The computer of the ship is cut every two hours.
const REPORTS_BETWEEN_CUTS: usize = REPORTS_PER_DAY / 12;

fn main() -> ExitCode {
    run(|words| match words {
        [] => one_week(),
        ["files", folder] => a_day_in_files(Path::new(folder)),
        ["board", port] => on_a_board::one_week(port),
        _ => Err("usage: ship-report [files <folder> | board <port>]".into()),
    })
}

/// The ship and the office, that received the same key by cable.
fn paired(key: &PairingKey) -> Result<(Reporter<Flash>, Voyage<Flash>), Box<dyn Error>> {
    let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
    let sealer = Sealer::new(start.clone(), Flash::new(start.clone()));
    let voyage = Voyage::new(start.clone(), Flash::new(start), Messages::new());
    Ok((Reporter::new(sealer, Waiting::default()), voyage))
}

fn one_week() -> Told {
    let reports = voyage(1, DAYS * REPORTS_PER_DAY);
    let (mut reporter, mut voyage) = paired(&pairing_key()?)?;
    let mut satellite = Satellite::default();
    for report in &reports {
        reporter.add(*report)?;
        if report[0] == ALARM_MINUTE {
            reporter.close_message()?; // water in the hold: the office knows at once
        }
        reporter.send(|message| satellite.takes(message));
    }
    reporter.close_message()?; // in the harbour
    while reporter.send(|message| satellite.takes(message)) > 0 {}

    // Messages come in the order that they like, and the computer of the office starts again after each of them.
    satellite.messages.reverse();
    for message in &satellite.messages {
        voyage.receive(message)?;
        voyage = restarted(voyage)?;
    }
    if !voyage.reports().eq(&reports) {
        return Err("the office has other reports than the ship".into());
    }

    let plain_messages = reports.len().div_ceil(LARGEST_MESSAGE_BYTES / PLAIN_REPORT_BYTES);
    let protobuf_messages = messages_in_protobuf(&reports);
    let packed_messages = satellite.messages.len();
    let missing = voyage.missing().messages;
    let mut told = vec![
        format!("{} reports in {DAYS} days", reports.len()),
        format!(
            "messages to pay for: {plain_messages} as they are, {protobuf_messages} in protobuf, {packed_messages} packed and sealed"
        ),
        format!("tries that the satellite did not take: {}", satellite.refused),
        format!("missing in the office, where the last one came first: {missing}"),
    ];
    if let Some((latitude, longitude)) = voyage.position_at(3 * 24 * 60) {
        told.push(format!("after three days: {latitude:.3}, {longitude:.3}"));
    }
    told.push(String::new());
    told.extend(a_pirate_tries(&satellite.messages, &reporter, voyage)?);
    Ok(told)
}

/// How many messages these reports fill in protobuf, not sealed: seven fields of the type `sint32`, in one `repeated` message.
fn messages_in_protobuf(reports: &[Report]) -> usize {
    const TAG_BYTES: usize = 1;
    const BITS_PER_BYTE: u32 = 7;
    let field_bytes = |value: &i32| {
        let zigzag = ((value << 1) ^ (value >> 31)).cast_unsigned();
        let bits = (u32::BITS - zigzag.leading_zeros()).max(1);
        TAG_BYTES + bits.div_ceil(BITS_PER_BYTE) as usize
    };
    let (mut messages, mut room) = (0, 0);
    for report in reports {
        let length = 2 + report.iter().map(field_bytes).sum::<usize>(); // its own tag, and its length
        if length > room {
            (messages, room) = (messages + 1, LARGEST_MESSAGE_BYTES);
        }
        room -= length;
    }
    messages
}

/// The office starts again, from its database and from what it kept.
fn restarted(mut voyage: Voyage<Flash>) -> Result<Voyage<Flash>, Box<dyn Error>> {
    voyage.keep()?;
    let kept = voyage.kept().clone();
    Ok(Voyage::new(kept.saved(), kept, voyage.messages().clone()))
}

/// The box is an ordinary computer, whose power is cut every two hours. The key came by cable: here, `folder` is both the ship and the office.
fn a_day_in_files(folder: &Path) -> Told {
    refuse_if_there(&folder.to_string_lossy())?;
    let (ship_key, office_key) = (folder.join("ship/box.key"), folder.join("office/box.key"));
    for key_file in [&ship_key, &office_key] {
        make_folder(key_file.parent().unwrap_or(folder))?;
    }
    new_key(&ship_key)?;
    fs::copy(&ship_key, &office_key)?;

    let reports = voyage(1, REPORTS_PER_DAY);
    let mut satellite = Satellite::default();
    let mut starts = 1; // in the harbour
    for between_cuts in reports.chunks(REPORTS_BETWEEN_CUTS) {
        // The power is back: what gathered and what waited is still there.
        starts += 1;
        let mut aboard = Aboard::start(&ship_key)?;
        for report in between_cuts {
            aboard.add(*report)?;
            aboard.send(|message| satellite.takes(message))?;
        }
    }
    let mut aboard = Aboard::start(&ship_key)?;
    aboard.close_message()?;
    while aboard.send(|message| satellite.takes(message))? > 0 {}

    let mut database = Messages::new();
    for message in &satellite.messages {
        // The office starts again before each message, from its database and from the file beside its key.
        let mut voyage = Voyage::beside(&office_key, database.clone())?;
        let Came { number, message, .. } = voyage.receive(message)?;
        database.insert(number, message.clone()); // yours: a row for each report, with this number
        voyage.keep()?;
    }
    let voyage = Voyage::beside(&office_key, database)?;
    if !voyage.reports().eq(&reports) {
        return Err("the office has other reports than the ship".into());
    }
    let missing = voyage.missing();
    Ok(vec![
        format!("{} reports in a day, and the computer started {starts} times", reports.len()),
        format!("messages to pay for: {}", satellite.messages.len()),
        format!("missing in the office: {}", missing.messages),
        format!(
            "numbers that the computer may have left out when it started: {}",
            missing.at_most_more
        ),
    ])
}

/// Somebody who reads the mail of the office, where the satellite company sends the messages, and who can write there too.
fn a_pirate_tries(
    messages: &[Vec<u8>],
    reporter: &Reporter<Flash>,
    mut voyage: Voyage<Flash>,
) -> Told {
    let verdict = |received: Result<Came<'_>, Box<dyn Error>>| match received {
        Ok(_) => "taken".to_owned(),
        Err(refusal) => format!("refused, {refusal}"),
    };
    let last = messages.first().ok_or("no message came")?;
    let (mut false_reporter, mut false_office) = paired(&pairing_key()?)?;
    let mut told =
        vec![format!("a pirate looks for the position: {}", verdict(false_office.receive(last)))];
    told.push(format!("they send an old message again: {}", verdict(voyage.receive(last))));

    let mut false_messages = Vec::new();
    for _ in 0..=messages.len() {
        false_reporter.add([0, 3_870_000, -920_000, 0, 0, 0, 101_500])?;
        false_reporter.close_message()?;
    }
    false_reporter.send(|message| {
        false_messages.push(message.to_vec());
        true
    });
    let false_message = false_messages.last().ok_or("no false message")?;
    told.push(format!(
        "they say that the ship is in the harbour: {}",
        verdict(voyage.receive(false_message))
    ));

    // The computer of the office starts again, from what it saved: the old messages are still old.
    told.push(format!(
        "again, after the office has started again: {}",
        verdict(restarted(voyage)?.receive(last))
    ));

    let mut thief = Archive::new(reporter.memory().clone());
    let opened = messages.iter().filter(|message| thief.open(message).is_ok()).count();
    told.push(format!(
        "they board the ship, and read the memory of the box: it opens {opened} of its messages"
    ));
    Ok(told)
}

/// The sky, seen from a ship that rolls: one try out of three fails.
#[derive(Default)]
struct Satellite {
    messages: Vec<Vec<u8>>,
    tries: usize,
    refused: usize,
}

impl Satellite {
    fn takes(&mut self, message: &[u8]) -> bool {
        self.tries += 1;
        if self.tries.is_multiple_of(3) {
            self.refused += 1;
            return false;
        }
        self.messages.push(message.to_vec());
        true
    }
}

/// From Lisbon to the south-west, at twelve knots.
fn voyage(seed: u64, count: usize) -> Vec<Report> {
    let mut noise = Simulated::new(seed);
    let mut report = [0, 3_870_000, -920_000, 120, 225, 140, 101_500];
    (0..)
        .step_by(10)
        .take(count)
        .map(|minute| {
            report[0] = minute;
            report[1] -= 2_620 + noise.noise(12);
            report[2] -= 3_350 + noise.noise(12);
            for (value, width) in report[3..].iter_mut().zip([1, 1, 3, 6]) {
                *value += noise.noise(width);
            }
            report
        })
        .collect()
}

#[cfg(test)]
#[path = "../shared/board_in_a_thread.rs"]
mod board_in_a_thread;
#[cfg(test)]
#[path = "../shared/cut_flash.rs"]
mod cut_flash;
#[cfg(test)]
mod firmware;
#[cfg(test)]
#[path = "../shared/key_sectors.rs"]
mod key_sectors;
#[cfg(test)]
#[path = "../shared/on_board.rs"]
mod on_board;
#[cfg(test)]
mod tests;
