//! A flight of ten minutes, with the recorder on a board at the end of a cable. Another one, on your computer, has the same key and writes the
//! same lines: both chips must hold the same, to the last byte.

use crate::board::Board;
use crate::cable::Kind;
use crate::command::Told;
use crate::device::{Recorder, SECTOR_BYTES};
use crate::sealed::Sealer;
use crate::{Chip, explained, first, lines_of_a_flight, reader, simulated};

/// What the board has for the log: `log_sectors` in its program.
const SECTORS: usize = 112;
const LINES: usize = 24_000;
/// `SHOCK` and `COPIED_BYTES` in `firmware.rs`.
const SHOCK: &[u8] = b"shock";
const COPIED_BYTES: usize = 1024;

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn fly(port: &str) -> Told {
    let key = simulated::pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let mut chip = Chip::erased(SECTORS);
    let numbers = simulated::Flash::new(first(&key)?);
    let mut twin = Recorder::new(&mut chip, Sealer::new(numbers.saved(), numbers))?;
    let mut text = Vec::new();
    for line in lines_of_a_flight(1, LINES) {
        let said = board.ask(Kind::Measure, line.as_bytes(), |_| None)?;
        if !said.is_empty() {
            return Err(format!("the board says: {}", String::from_utf8_lossy(&said)).into());
        }
        twin.write_line(&line).map_err(explained)?;
        text.extend(line.as_bytes());
        text.push(b'\n');
    }
    board.ask(Kind::Do, SHOCK, |_| None)?;
    twin.save().map_err(explained)?;

    let mut copy = Vec::new();
    for place in (0..SECTORS * SECTOR_BYTES).step_by(COPIED_BYTES) {
        copy.extend(board.ask(Kind::Do, &(place as u32).to_be_bytes(), |_| None)?);
    }
    if copy != chip.bytes {
        return Err(
            "the chip of the board holds something else than the one on the computer".into()
        );
    }
    let recording = reader::read(&copy, first(&key)?);
    if !text.ends_with(&recording.text) || !recording.damaged.is_empty() {
        return Err("the log is not the end of the flight".into());
    }
    Ok(vec![
        format!("{LINES} lines went through the board: {} bytes", text.len()),
        format!(
            "{} bytes of them come back, from {} sectors",
            recording.text.len(),
            recording.sectors
        ),
        "a recorder on the computer writes the same, to the last byte".to_owned(),
    ])
}
