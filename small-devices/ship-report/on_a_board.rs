//! The week of `main.rs`, with the box of the ship on a board at the end of a cable. A second box, on your computer, has the same key and
//! measures the same: both must say the same, to the last byte.

use crate::board::{Board, Exchanges};
use crate::cable::Kind;
use crate::command::Told;
use crate::simulated::pairing_key;
use crate::{ALARM_MINUTE, DAYS, REPORTS_PER_DAY, Satellite, numbers, paired, voyage};

/// What the box does at once when it must not wait: `ALARM` in `firmware.rs`.
const ALARM: &[u8] = b"alarm";
const WENT: &[u8] = b"it went";

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn one_week(port: &str) -> Told {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let (mut twin, mut office) = paired(&key)?;
    let reports = voyage(1, DAYS * REPORTS_PER_DAY);
    let mut satellite = Satellite::default();
    let mut radio = Exchanges::default();
    for report in &reports {
        board.ask(Kind::Measure, &numbers::to_bytes(&[*report]), |_| None)?;
        let asked = if report[0] == ALARM_MINUTE { ALARM } else { b"" };
        board.ask(Kind::Do, asked, |message| {
            let went = satellite.takes(message).then(|| WENT.to_vec());
            radio.add(message, went)
        })?;
    }
    // In the harbour, until the last message went.
    let mut is_over = false;
    while !is_over {
        is_over = true;
        board.ask(Kind::Do, ALARM, |message| {
            is_over = satellite.takes(message);
            radio.add(message, is_over.then(|| WENT.to_vec()))
        })?;
    }

    for message in &satellite.messages {
        office.receive(message)?;
    }
    if !office.reports().eq(&reports) {
        return Err("the office has other reports than the ship".into());
    }
    let mut messages = Vec::new();
    for report in &reports {
        twin.add(*report)?;
        if report[0] == ALARM_MINUTE {
            twin.close_message()?;
        }
    }
    twin.close_message()?;
    twin.send(|message| {
        messages.push(message.to_vec());
        true
    });
    if messages != satellite.messages {
        return Err("the board says something else than the same box on the computer".into());
    }
    let bytes: usize = messages.iter().map(Vec::len).sum();
    Ok(vec![
        format!("{} reports in {DAYS} days went through the board", reports.len()),
        format!("messages to pay for: {}, {} bytes each", messages.len(), bytes / messages.len()),
        format!("tries that the satellite did not take: {}", satellite.refused),
        "a box on the computer says the same, to the last byte".to_owned(),
    ])
}
