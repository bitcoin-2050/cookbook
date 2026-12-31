//! Half a year with the reader on a board at the end of a cable. Another reader, on your computer, has the same key and the same days: both
//! memories must hold the same, to the last byte.

use crate::board::Board;
use crate::cable::Kind;
use crate::command::Told;
use crate::device::{Day, MEMORY_BYTES};
use crate::doctor::read;
use crate::simulated::pairing_key;
use crate::{Reader, explained, first, numbers, worn};

const DAYS: u16 = 180;
/// `SCREEN` and `COPIED_BYTES` in `firmware.rs`.
const SCREEN: &[u8] = b"screen";
const COPIED_BYTES: usize = 1024;

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn half_a_year(port: &str) -> Told {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let mut memory = vec![0xFF; MEMORY_BYTES];
    let reader = Reader::new(&first(&key)?);
    let mut twin = reader.diary(&memory);
    let days = worn(1, DAYS);
    for day in &days {
        let numbers: Vec<[i32; 1]> =
            [i32::from(day.number)].iter().chain(&day.measures).map(|number| [*number]).collect();
        board.ask(Kind::Measure, &numbers::to_bytes(&numbers), |_| None)?;
        twin.add(day, |place, byte| memory[place] = byte).map_err(explained)?;
    }
    let shown = board.ask(Kind::Do, SCREEN, |_| None)?;
    let shown: Vec<[i32; 1]> = numbers::from_bytes(&shown).ok_or("the board shows no days")?;
    let expected: Vec<[i32; 1]> =
        twin.last_days(&memory).map(|day| [i32::from(day.number)]).collect();
    if shown != expected {
        return Err("the board shows other days than the reader on the computer".into());
    }

    let mut copy = Vec::new();
    for place in (0..MEMORY_BYTES).step_by(COPIED_BYTES) {
        copy.extend(board.ask(Kind::Do, &(place as u32).to_be_bytes(), |_| None)?);
    }
    if copy != memory {
        return Err("the memory of the board holds something else than the one here".into());
    }
    let seen: Vec<Day> = read(&copy, first(&key)?);
    if !days.ends_with(&seen) {
        return Err("the doctor sees other days than those that were measured".into());
    }
    Ok(vec![
        format!("{DAYS} days went through the board"),
        format!("the screen shows the last {}", shown.len()),
        format!("the doctor sees the last {}", seen.len()),
        "a reader on the computer writes the same, to the last byte".to_owned(),
    ])
}
