//! The black box of a machine: a log on a flash chip that a cut of power does not destroy.
//!
//! `flight-recorder fly <key> <chip>`: a flight that ends badly, with the new key of the machine and the copy of its chip in two files
//! `flight-recorder read <key> <chip> <log>`: the log, from the copy of a chip
//! `flight-recorder erase <chip> <sector> <copy>`: the same chip, where somebody erased a sector
//! `flight-recorder board <port>`: a flight with the recorder on a board at the end of a cable

extern crate alloc;

use std::convert::Infallible;
use std::fs;
use std::ops::Range;
use std::path::Path;
use std::process::ExitCode;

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
mod on_a_board;
mod reader;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/simulated.rs"]
mod simulated;

use command::{Told, counted, refuse_if_there, run, write_new};
use device::{Flash, MESSAGES_PER_KEY, NotWritten, Recorder, SECTOR_BYTES};
use key_files::{new_key, read_key};
use reader::Hole;
use sealed::{Direction, PairingKey, Saved, Sealer};
use simulated::Simulated;

/// 1 MB, a small chip. Yours may have 16.
const SECTORS: usize = 256;
const LINES_PER_SECOND: usize = 200;
const FLIGHT_LINES: usize = 10 * 60 * LINES_PER_SECOND;
/// This chip has flown for a year.
const WORN_SECTOR: usize = 40;

fn main() -> ExitCode {
    run(|words| {
        match words {
        ["fly", key, chip] => {
            refuse_if_there(chip)?;
            fly(&new_key(Path::new(key))?, chip)
        }
        ["read", key, chip, log] => {
            refuse_if_there(log)?;
            read(&read_key(Path::new(key))?, chip, log)
        }
        ["erase", chip, sector, copy] => erase(chip, sector, copy),
        ["board", port] => on_a_board::fly(port),
        _ => Err("usage: flight-recorder fly <key> <chip> | read <key> <chip> <log> | erase <chip> <sector> <copy> | board <port>"
            .into()),
    }
    })
}

fn first(key: &PairingKey) -> Result<Saved, &'static str> {
    key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")
}

fn fly(key: &PairingKey, path: &str) -> Told {
    let mut chip = Chip { worn: vec![WORN_SECTOR], ..Chip::erased(SECTORS) };
    let numbers = simulated::Flash::new(first(key)?);
    let mut recorder = Recorder::new(&mut chip, Sealer::new(numbers.saved(), numbers))?;
    let mut text_bytes = 0;
    for line in lines_of_a_flight(1, FLIGHT_LINES) {
        text_bytes += line.len() + 1;
        recorder.write_line(&line).map_err(explained)?;
    }
    // The shock: the recorder feels it, writes what it holds, and the power goes in the middle of that.
    recorder.save().map_err(explained)?;
    chip.cut_the_power();
    write_new(path, &chip.bytes)?;
    Ok(vec![
        format!("{text_bytes} bytes of log were written on a chip of {}", chip.bytes.len()),
        format!("{path}: the copy of the chip, after the crash"),
    ])
}

fn explained(reason: NotWritten<Infallible, Infallible>) -> String {
    match reason {
        NotWritten::Flash(never) => match never {},
        NotWritten::WornOut => "the chip is worn out".to_owned(),
        NotWritten::NotSealed(reason) => reason.to_string(),
    }
}

fn read(key: &PairingKey, path: &str, log: &str) -> Told {
    let chip = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let recording = reader::read(&chip, first(key)?);
    if recording.sectors == 0 {
        return Err(format!("{path}: nothing that this key opens").into());
    }
    let damaged = recording.damaged.iter();
    let mut told: Vec<String> =
        damaged.map(|(sector, reason)| format!("sector {sector}: {reason}")).collect();
    let holes = recording.holes.iter();
    told.extend(holes.map(|Hole { line, reason }| format!("{log}, line {line}: {reason}")));
    write_new(log, &recording.text)?;
    let lines = recording.text.split(|byte| *byte == b'\n').count() - 1;
    told.push(format!(
        "{log}: {}, {} bytes from {}",
        counted(lines, "line"),
        recording.text.len(),
        counted(recording.sectors, "sector")
    ));
    Ok(told)
}

fn erase(path: &str, sector: &str, copy: &str) -> Told {
    let mut chip = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let place = sector.parse().ok();
    let erased = place.and_then(|place| chip.chunks_mut(SECTOR_BYTES).nth(place));
    erased.ok_or(format!("{path}: it has no sector {sector}"))?.fill(0xFF);
    write_new(copy, &chip)?;
    Ok(vec![format!("{copy}: the same chip, with nothing in sector {sector}")])
}

/// A chip that behaves as a real one: erasing puts every bit to one, and writing only brings some to zero.
struct Chip {
    bytes: Vec<u8>,
    last_piece: Range<usize>,
    /// The sectors that no longer come back to ones. The chip does not say so.
    worn: Vec<usize>,
}

impl Chip {
    fn erased(sectors: usize) -> Self {
        Self { bytes: vec![0xFF; sectors * SECTOR_BYTES], last_piece: 0..0, worn: Vec::new() }
    }

    /// The last piece was being written: only its first half is there.
    fn cut_the_power(&mut self) {
        let Range { start, end } = self.last_piece;
        self.bytes[usize::midpoint(start, end)..end].fill(0xFF);
    }
}

impl Flash for &mut Chip {
    type Error = Infallible;

    fn sectors(&self) -> u32 {
        (self.bytes.len() / SECTOR_BYTES) as u32
    }

    fn read(&self, sector: u32, offset: usize, bytes: &mut [u8]) -> Result<(), Infallible> {
        let start = sector as usize * SECTOR_BYTES + offset;
        bytes.copy_from_slice(&self.bytes[start..start + bytes.len()]);
        Ok(())
    }

    fn erase(&mut self, sector: u32) -> Result<(), Infallible> {
        let start = sector as usize * SECTOR_BYTES;
        let bytes = &mut self.bytes[start..start + SECTOR_BYTES];
        bytes.fill(0xFF);
        if self.worn.contains(&(sector as usize)) {
            bytes.iter_mut().step_by(5).for_each(|byte| *byte &= 0xEF);
        }
        Ok(())
    }

    fn write(&mut self, sector: u32, offset: usize, bytes: &[u8]) -> Result<(), Infallible> {
        let start = sector as usize * SECTOR_BYTES + offset;
        self.last_piece = start..start + bytes.len();
        for (place, byte) in self.bytes[self.last_piece.clone()].iter_mut().zip(bytes) {
            *place &= byte;
        }
        Ok(())
    }
}

/// What the sensors of a drone say, 200 times a second: accelerations in m/s², rotations in degrees a second.
fn lines_of_a_flight(seed: u64, count: usize) -> impl Iterator<Item = String> {
    let mut noise = Simulated::new(seed);
    (0..count).map(move |number| {
        let mut thousandths = |width| f64::from(noise.noise(width)) / 1000.0;
        let (east, north, down) = (thousandths(40), thousandths(40), 9.81 + thousandths(60));
        let (roll, pitch, yaw) = (thousandths(300), thousandths(300), thousandths(300));
        let milliseconds = number * 1000 / LINES_PER_SECOND;
        format!(
            "{milliseconds:08} IMU ax={east:.3} ay={north:.3} az={down:.3} gx={roll:.2} gy={pitch:.2} gz={yaw:.2}"
        )
    })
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
