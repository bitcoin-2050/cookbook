//! What a sensor does: it gives a number to each reading, and signs both.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{File, TryLockError};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_p521_schnorr::{SIGNATURE_BYTES, SecretKey};
use bitcoin2050_primitives::hex;

use crate::files::{named, open_lock, with_ending};
use crate::keys::fresh_bytes;
use crate::list::{read_list, write_list};

/// Signed in front of each reading, so that nothing else that these keys sign is taken for one. Write your own.
const PURPOSE: &[u8] = b"reading of my-fleet v2\n";
/// The disk is written once for that many readings. A power cut skips as many numbers at most, and never gives one twice.
const NUMBERS_AT_ONCE: u64 = 100;
/// How far the numbers of a new sensor start behind the last one that the server has of the broken one, which may have signed much more than it could
/// send. One that speaks ten times a second needs three years for that many.
const NUMBERS_OF_THE_BROKEN_ONE: u64 = 1_000_000_000;
/// What a line may take, with its end. The server refuses a longer one.
pub const MOST_LINE_BYTES: usize = 1 << 16;

/// When the lines go to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    /// Each as soon as it is signed.
    OneByOne,
    /// All together, once `stop` has said that their numbers are taken. If anything goes wrong before, nobody has seen them, and the numbers serve
    /// again.
    Together,
}

pub struct Sensor {
    number: u32,
    key: SecretKey,
    next: u64,
    /// The disk already says that the numbers before this one are taken.
    reserved_until: u64,
    kept: PathBuf,
    leaving: Leaving,
    /// Nobody else signs with this key until it goes.
    _lock: File,
}

impl Sensor {
    /// `kept` is a small file of the sensor, where it finds its next number after a stop. The first time, it may be missing. If another program signs
    /// with this key, this waits until it ends, and goes on from there.
    pub fn start(
        sensor: u32,
        key: SecretKey,
        kept: &Path,
        leaving: Leaving,
    ) -> Result<Self, String> {
        let lock = wait_for_our_turn(kept)?;
        let next = next_number(kept, sensor)?;
        let kept = kept.to_owned();
        Ok(Self { number: sensor, key, next, reserved_until: next, kept, leaving, _lock: lock })
    }

    /// The line to send, with its end: `<sensor> <number> <reading> <signature in hexadecimal>`.
    pub fn sign(&mut self, reading: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        let after = self.next.checked_add(1).ok_or("this sensor has no number left")?;
        let start = format!("{} {} ", self.number, self.next);
        let around = start.len() + " ".len() + 2 * SIGNATURE_BYTES + "\n".len();
        if reading.contains(&b'\n') || around + reading.len() > MOST_LINE_BYTES {
            let most = MOST_LINE_BYTES - around;
            return Err(format!("a reading is one line of {most} bytes at most").into());
        }
        if self.leaving == Leaving::OneByOne && self.next == self.reserved_until {
            self.keep(self.next.saturating_add(NUMBERS_AT_ONCE))?;
        }
        let to_sign = signed_bytes(self.number, self.next, reading);
        let signature = self.key.sign(&to_sign, &fresh_bytes()?)?;
        self.next = after;
        Ok([start.as_bytes(), reading, b" ", hex::encode(&signature).as_bytes(), b"\n"].concat())
    }

    /// Writes down where this sensor goes on, before a stop that you choose: no number is skipped.
    pub fn stop(mut self) -> Result<(), String> {
        self.keep(self.next)
    }

    fn keep(&mut self, next: u64) -> Result<(), String> {
        write_next(&self.kept, self.number, next)?;
        self.reserved_until = next;
        Ok(())
    }
}

/// All that a sensor does, from its start to its stop: each line of `readings` is signed, and goes to the server at once. `kept` is a file beside its
/// key, `sensor-7.secret.next` for example, where it finds its next number when it starts again.
pub fn live(
    sensor: u32,
    key: SecretKey,
    kept: &Path,
    readings: impl BufRead,
    server: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let mut sensor = Sensor::start(sensor, key, kept, Leaving::OneByOne)?;
    for reading in readings.split(b'\n') {
        server.write_all(&sensor.sign(without_return(&reading?))?)?;
        server.flush()?;
    }
    Ok(sensor.stop()?)
}

/// Windows ends its lines with two characters.
pub fn without_return(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// For a new sensor that takes the place of a broken one, with the same key: `last` is the last number that the server has. Closer to it, a line that
/// somebody kept of the old sensor would take the number of a true one.
pub fn start_after(kept: &Path, sensor: u32, last: u64) -> Result<(), String> {
    let next = last.checked_add(1 + NUMBERS_OF_THE_BROKEN_ONE);
    start_from(kept, sensor, next.ok_or("a sensor has no number so large")?)
}

/// The first number of a sensor. The server refuses those that came already, so the numbers never go back.
pub fn start_from(kept: &Path, sensor: u32, next: u64) -> Result<(), String> {
    let _lock = wait_for_our_turn(kept)?;
    let known = next_number(kept, sensor)?;
    if next < known {
        return Err(named(kept, &format!("the numbers before {known} are taken")));
    }
    write_next(kept, sensor, next)
}

/// Where this sensor goes on: 1 if it has never signed. The file also says whose numbers these are: with the key of another sensor, the server would
/// refuse all that this one says.
pub fn next_number(kept: &Path, sensor: u32) -> Result<u64, String> {
    if !kept.exists() {
        return Ok(1);
    }
    let text = read_list(kept)?;
    let read = || {
        let (whose, next) = text.trim().split_once(' ')?;
        Some((whose.parse::<u32>().ok()?, next.parse().ok()?))
    };
    let (whose, next) = read().ok_or_else(|| {
        named(kept, &"this is not the number of a sensor, then that of its next reading")
    })?;
    if whose != sensor {
        let other = format!("the key beside it is that of the sensor {whose}, and not {sensor}");
        return Err(named(kept, &other));
    }
    Ok(next)
}

/// To tell before a sensor starts: the file that says its next number is written with its key, and somebody copied the key alone. Its first readings
/// would be refused by a server that has heard it before, and nobody would know why.
pub fn numbers_are_missing(kept: &Path, sensor: u32) -> Option<String> {
    let start = "this file goes with the key, and is not there: the numbers of this sensor start at 1. The server refuses those that it has already";
    let missing =
        format!("{start}. If sensor {sensor} has spoken before, stop here, and take `replace`");
    (!kept.exists()).then(|| named(kept, &missing))
}

/// Hold the lock.
fn write_next(kept: &Path, sensor: u32, next: u64) -> Result<(), String> {
    write_list(kept, &format!("{sensor} {next}\n"))
}

/// Two programs that sign with one key would give the same numbers. The lock is a file beside the number, and goes with what this returns. We wait as long as
/// it takes: a program that is starting, and has a copy of our files for an instant, costs a line on the screen at most.
fn wait_for_our_turn(kept: &Path) -> Result<File, String> {
    let lock_file = with_ending(kept, ".lock");
    let take = || -> io::Result<File> {
        let lock = open_lock(&lock_file)?;
        match lock.try_lock() {
            Err(TryLockError::WouldBlock) => {
                let waits = "another program signs with this key. We wait for its end";
                // In one piece: that program may write in the same terminal.
                io::stderr().write_all((named(kept, &waits) + "\n").as_bytes()).ok();
                lock.lock()?;
            }
            tried => tried?,
        }
        Ok(lock)
    };
    take().map_err(|error| named(&lock_file, &error))
}

/// The number of the sensor and that of the reading are signed too: nobody moves a reading to another sensor or to another time.
pub fn signed_bytes(sensor: u32, number: u64, reading: &[u8]) -> Vec<u8> {
    [PURPOSE, format!("{sensor}\n{number}\n").as_bytes(), reading].concat()
}
