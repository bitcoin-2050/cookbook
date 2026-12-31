//! Signs what the sensors of a fleet measure, and finds the false lines among millions.
//!
//! `signed-readings new-fleet <folder>`: `fleet.seed`, the one secret to save. Every key of the fleet comes from it
//! `signed-readings list <folder> <count>`: the public keys of the sensors 1 to `count`, in the file `sensors`
//! `signed-readings key <folder> <sensor> [next number]`: the file `sensor-<number>.secret`, to put in the sensor. The number of its next reading is
//! beside it, in the file `sensor-<number>.secret.next`
//! `signed-readings replace <folder> <sensor> <last number that came>`: the same two files, for a new sensor in the place of a broken one
//! `signed-readings forget <folder> <sensor>`: a sensor that was lost or stolen
//! `signed-readings live <sensor key> <sensor>`: what runs in the sensor. Each line that comes is signed, and leaves at once
//! `signed-readings sign <sensor key> <sensor> <readings> <signed readings>`: the same for a file
//! `signed-readings listen <sensors> <address> <folder>`: the server that every sensor calls. What is good goes in `<folder>/readings.log`
//! `signed-readings put-away <folder> <file>`: with the server stopped, `readings.log` goes in this file, and each number stays known
//! `signed-readings check <sensors> <signed readings> [last numbers] [good readings]`: what the server does, without any secret. The good lines go
//! in a new file, for whoever wants them alone

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/files.rs"]
mod files;
mod fleet;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/keys.rs"]
mod keys;
#[path = "../shared/list.rs"]
mod list;
mod listener;
#[cfg(all(test, unix))]
#[path = "../../trades/shared/little_room.rs"]
mod little_room;
mod sensor;
mod server;
#[cfg(test)]
#[path = "../../trades/shared/stage.rs"]
mod stage;
use counted::counted;

use files::{Readers, named, with_ending, write_new};
use fleet::{
    SEED_FILE, SENSORS_FILE, forget, list_public_keys, new_fleet, read_public_keys,
    write_sensor_key,
};
use keys::read_secret_key;
use list::{lock_for, read_list, write_list};
use listener::{Readings, listen};
use sensor::{
    Leaving, Sensor, live, next_number, numbers_are_missing, start_after, start_from,
    without_return,
};
use server::{LastNumbers, Line, check, from_lines, to_lines};

/// Beside the key of a sensor, its next number.
const NEXT: &str = ".next";
const MOST_LINES_SHOWN: usize = 20;
const USAGE: &str = "usage: signed-readings new-fleet <folder>
       signed-readings list <folder> <count>
       signed-readings key <folder> <sensor> [next number]
       signed-readings replace <folder> <sensor> <last number that came>
       signed-readings forget <folder> <sensor>
       signed-readings live <sensor key> <sensor>
       signed-readings sign <sensor key> <sensor> <readings> <signed readings>
       signed-readings listen <sensors> <address> <folder>
       signed-readings put-away <folder> <file>
       signed-readings check <sensors> <signed readings> [last numbers] [good readings]";

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let [verb, key, sensor] = arguments.as_slice() else {
        return command::answer(run);
    };
    if verb != "live" {
        return command::answer(run);
    }
    // What it prints is for the server: nothing comes after the last line.
    match sign_what_comes(Path::new(key), sensor) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            command::tell(error);
            ExitCode::FAILURE
        }
    }
}

fn sign_what_comes(key: &Path, sensor: &OsStr) -> Result<(), Box<dyn Error>> {
    let (kept, key, sensor) =
        (with_ending(key, NEXT), read_secret_key(key)?, sensor_number(sensor)?);
    if let Some(line) = numbers_are_missing(&kept, sensor) {
        command::tell(line);
    }
    live(sensor, key, &kept, io::stdin().lock(), &mut io::stdout().lock())
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [verb, folder] if verb == "new-fleet" => {
            new_fleet(Path::new(folder))?;
            Ok(format!("{}/{SEED_FILE}: save it, and show it to nobody", folder.display()))
        }
        [verb, folder, count] if verb == "list" => {
            let listed = list_public_keys(Path::new(folder), sensor_number(count)?)?;
            let listed = counted(listed as u64, "public key");
            Ok(format!("{}/{SENSORS_FILE}: {listed}, for the server", folder.display()))
        }
        [verb, folder, sensor, next @ ..] if verb == "key" && next.len() <= 1 => {
            let next = next.first().map(|next| reading_number(next)).transpose()?;
            let sensor = sensor_number(sensor)?;
            let key = write_sensor_key(Path::new(folder), sensor)?;
            let kept = with_ending(&key, NEXT);
            // Always written: this file also says whose key is beside it.
            start_from(&kept, sensor, next.unwrap_or(next_number(&kept, sensor)?))?;
            ready(&key, sensor)
        }
        [verb, folder, sensor, last] if verb == "replace" => {
            let (sensor, last) = (sensor_number(sensor)?, reading_number(last)?);
            let key = write_sensor_key(Path::new(folder), sensor)?;
            start_after(&with_ending(&key, NEXT), sensor, last)?;
            ready(&key, sensor)
        }
        [verb, folder, sensor] if verb == "forget" => {
            forget(Path::new(folder), sensor_number(sensor)?)?;
            Ok(format!("{}/{SENSORS_FILE}: without sensor {}", folder.display(), sensor.display()))
        }
        [verb, key, sensor, readings, signed] if verb == "sign" => {
            let count = sign_file(Path::new(key), sensor_number(sensor)?, readings, signed)?;
            Ok(format!("{}: {} signed", signed.display(), counted(count, "reading")))
        }
        [verb, folder, file] if verb == "put-away" => {
            let file = Path::new(file);
            Readings::open(Path::new(folder))?.put_away(file)?;
            Ok(format!("{}: every reading until now; each of them stays known", file.display()))
        }
        [verb, sensors, address, folder] if verb == "listen" => {
            let keys = read_public_keys(Path::new(sensors))?;
            let readings = Readings::open(Path::new(folder))?;
            let address = address.to_string_lossy();
            let listener =
                TcpListener::bind(&*address).map_err(|error| format!("{address}: {error}"))?;
            command::tell(format!("the sensors are heard on {address}"));
            listen(&listener, keys, readings, |from, line| match line {
                Line::Good(reading) => {
                    // Nobody reads this output any more? The reading is in the folder.
                    let line = String::from_utf8_lossy(reading.line);
                    writeln!(io::stdout(), "{line}").ok();
                }
                Line::Refused(why) => command::tell(format!("{from}: {why}")),
            })
        }
        [verb, sensors, signed] if verb == "check" => {
            check_file(sensors, signed, &mut LastNumbers::new(), |_| Ok(()))?.answer()
        }
        [verb, sensors, signed, last, good @ ..] if verb == "check" && good.len() <= 1 => {
            let last = Path::new(last);
            let _lock = lock_for(last)?;
            let mut last_numbers = read_last_numbers(last)?;
            let good = good.first().map(Path::new);
            let summary = check_and_keep(sensors, signed, &mut last_numbers, good)?;
            // After the good lines: if the power goes off here, they come again, and none is lost.
            write_last_numbers(last, &last_numbers)?;
            summary.answer()
        }
        _ => Err(USAGE.into()),
    }
}

/// The two files that go in a sensor are there.
fn ready(key: &Path, sensor: u32) -> Result<String, Box<dyn Error>> {
    let next = next_number(&with_ending(key, NEXT), sensor)?;
    Ok(format!("{}: for this sensor alone, from the number {next}", key.display()))
}

/// Signs a file line by line, whatever its bytes are, as a sensor signs what it measures.
fn sign_file(
    key: &Path,
    sensor: u32,
    readings: &OsStr,
    signed: &OsStr,
) -> Result<u64, Box<dyn Error>> {
    let (key, kept) = (read_secret_key(key)?, with_ending(key, NEXT));
    if let Some(line) = numbers_are_missing(&kept, sensor) {
        command::tell(line);
    }
    let mut sensor = Sensor::start(sensor, key, &kept, Leaving::Together)?;
    let readings = Path::new(readings);
    let mut source = BufReader::new(File::open(readings).map_err(|error| named(readings, &error))?);
    let mut count = 0;
    // An error while this file is read would else accuse the one that is written.
    let mut unread = None;
    let written = write_new(Path::new(signed), Readers::Everybody, |file| {
        let mut output = BufWriter::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = source.read_until(b'\n', &mut line);
            if read.inspect_err(|error| unread = Some(named(readings, error)))? == 0 {
                break;
            }
            let reading = without_return(line.strip_suffix(b"\n").unwrap_or(&line));
            let signed_line = sensor.sign(reading).map_err(|error| {
                let place = format!("line {}: {error}", count + 1);
                unread = Some(named(readings, &place));
                io::Error::other(place)
            })?;
            output.write_all(&signed_line)?;
            count += 1;
        }
        output.flush()?;
        // The file has its name after this, so nobody has read a line of it yet.
        sensor.stop().map_err(io::Error::other)
    });
    written.map_err(|error| unread.unwrap_or(error))?;
    Ok(count)
}

/// The good lines go in a file of their own, that is whole or not there.
fn check_and_keep(
    sensors: &OsStr,
    signed: &OsStr,
    last_numbers: &mut LastNumbers,
    good: Option<&Path>,
) -> Result<Summary, Box<dyn Error>> {
    let Some(good) = good else {
        return check_file(sensors, signed, last_numbers, |_| Ok(()));
    };
    let mut summary = Summary::default();
    // An error of the signed readings would else accuse the file of the good ones.
    let mut unread = None;
    let written = write_new(good, Readers::Everybody, |file| {
        let mut file = BufWriter::new(file);
        let mut unwritten = None;
        let checked = check_file(sensors, signed, last_numbers, |line| {
            let written = file.write_all(line).and_then(|()| file.write_all(b"\n"));
            written.map_err(|error| {
                unwritten = Some(error);
                io::Error::other("this line was not kept")
            })
        });
        match checked {
            Ok(checked) => summary = checked,
            Err(error) => {
                return Err(unwritten.unwrap_or_else(|| {
                    unread = Some(error);
                    io::Error::other("the readings were not checked")
                }));
            }
        }
        file.flush()
    });
    if let Some(error) = unread {
        return Err(error);
    }
    written?;
    Ok(summary)
}

/// `keep` takes each good line, without its end.
fn check_file(
    sensors: &OsStr,
    signed: &OsStr,
    last_numbers: &mut LastNumbers,
    mut keep: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<Summary, Box<dyn Error>> {
    let (keys, signed) = (read_public_keys(Path::new(sensors))?, Path::new(signed));
    let known: BTreeMap<u32, u64> =
        last_numbers.iter().map(|(sensor, came)| (*sensor, came.last)).collect();
    let mut summary = Summary::default();
    let file = File::open(signed).map_err(|error| named(signed, &error))?;
    check(file, &keys, last_numbers, |line| {
        summary.line_count += 1;
        let place = summary.line_count;
        match line {
            Line::Good(reading) => {
                keep(reading.line)?;
                if reading.is_late {
                    let (sensor, number) = (reading.sensor, reading.number);
                    summary.late.add(|| {
                        format!("line {place}: number {number} of sensor {sensor} comes late")
                    });
                }
            }
            Line::Refused(why) => summary.refused.add(|| format!("line {place}: {why}")),
        }
        Ok(())
    })
    .map_err(|error| named(signed, &error))?;
    summary.look_for_the_missing(last_numbers, &known);
    Ok(summary)
}

/// What there is to say of all the lines.
#[derive(Default)]
struct Summary {
    line_count: u64,
    refused: Told,
    late: Told,
    holes: Told,
    /// How many readings a sensor made, that never came.
    missing: u128,
}

/// The first ones are enough to see what happens, and all are counted.
#[derive(Default)]
struct Told {
    first: Vec<String>,
    count: usize,
}

impl Told {
    fn add(&mut self, line: impl FnOnce() -> String) {
        self.count += 1;
        if self.first.len() < MOST_LINES_SHOWN {
            self.first.push(line());
        }
    }

    fn lines(self) -> Vec<String> {
        let mut lines = self.first;
        if self.count > lines.len() {
            lines.push(format!("and {} more", self.count - lines.len()));
        }
        lines
    }
}

impl Summary {
    /// Once all has been read: what was late has come. The holes that were there before, `known` being the last numbers of then, were told before.
    fn look_for_the_missing(&mut self, last_numbers: &LastNumbers, known: &BTreeMap<u32, u64>) {
        for (sensor, came) in last_numbers {
            let known = known.get(sensor).copied().unwrap_or(0);
            for (first, last) in came.holes.range(known..) {
                self.missing += u128::from(last - first) + 1;
                self.holes.add(|| {
                    if first == last {
                        format!("sensor {sensor}: number {first} never came")
                    } else {
                        format!("sensor {sensor}: numbers {first} to {last} never came")
                    }
                });
            }
        }
    }

    fn answer(self) -> Result<String, Box<dyn Error>> {
        let (count, refused, missing) = (self.line_count, self.refused.count, self.missing);
        let late = if self.late.count == 0 {
            String::new()
        } else {
            format!(", {} late", self.late.count)
        };
        if count == 0 {
            return Err("0 readings: there is nothing in this file. What the sensors sent was lost, or taken away".into());
        }
        let mut told = [self.refused, self.holes, self.late].map(Told::lines).concat();
        let readings = counted(count, "reading");
        if refused == 0 && missing == 0 {
            told.push(format!("{readings}, all good{late}"));
            return Ok(told.join("\n"));
        }
        told.push(format!("{readings}: {refused} refused, {missing} missing{late}"));
        Err(told.join("\n").into())
    }
}

fn write_last_numbers(path: &Path, last_numbers: &LastNumbers) -> Result<(), String> {
    write_list(path, &to_lines(last_numbers))
}

fn read_last_numbers(path: &Path) -> Result<LastNumbers, String> {
    if !path.exists() {
        return Ok(LastNumbers::new());
    }
    // Forgotten numbers would let old readings in again.
    from_lines(&read_list(path)?).ok_or_else(|| named(path, &"these are not the last numbers"))
}

fn reading_number(text: &OsStr) -> Result<u64, String> {
    let number = text.to_str().and_then(|text| text.parse().ok()).filter(|number| *number > 0);
    number.ok_or_else(|| format!("{}: the numbers are counted from 1", text.display()))
}

fn sensor_number(text: &OsStr) -> Result<u32, String> {
    let number = text.to_str().and_then(|text| text.parse().ok()).filter(|number| *number > 0);
    number.ok_or_else(|| format!("{}: sensors are counted from 1", text.display()))
}

#[cfg(test)]
mod tests;
