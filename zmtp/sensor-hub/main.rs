//! Takes the measures of many sensors, and gives each screen those that it wants. Nobody else reads them, or adds one.
//!
//! `sensor-hub try`: a sensor, a screen, and somebody who holds the cable
//! `sensor-hub new-key <folder> <name>`: once for each sensor and each screen
//! `sensor-hub serve <address> <keys of the sensors> <address> <keys of the screens>`: in the middle, one address for each
//! `sensor-hub send <address> <key> <what is measured>`: on a device
//! `sensor-hub show <address> <key> <start of a name>`: on a screen

extern crate alloc;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[path = "../shared/again.rs"]
mod again;
#[path = "../shared/command_line.rs"]
mod command_line;
mod demo;
mod ends;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod hub;
#[path = "../shared/intruder.rs"]
mod intruder;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/link.rs"]
mod link;
#[path = "../shared/recent.rs"]
mod recent;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/session.rs"]
mod session;

use again::for_ever;
use command_line::{print, show, warn};
use ends::{Screen, Sensor};
use hub::{Door, line_of_the_screens, line_of_the_sensors};
use link::{Line, Report, listen_on, new_key_for};

const USAGE: &str = "give try, or new-key <folder> <name>, \
                     or serve <address> <keys of the sensors> <address> <keys of the screens>, \
                     or send <address> <key> <what is measured>, or show <address> <key> <start of a name>";
const TIME_BETWEEN_MEASURES: Duration = Duration::from_secs(1);

fn main() -> ExitCode {
    command_line::run("sensor-hub", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    let report: Report = Arc::new(warn);
    match words {
        ["try"] => demo::play()?.iter().for_each(print),
        ["new-key", folder, name] => print(new_key_for(folder, name)?),
        ["serve", sensors, their_keys, screens, screen_keys] => {
            let sensors = door(line_of_the_sensors(Arc::clone(&report)), sensors, their_keys)?;
            let screens = door(line_of_the_screens(report), screens, screen_keys)?;
            hub::serve(sensors, screens)?;
        }
        ["send", address, key, kind] => {
            let sensor = Arc::new(Sensor::new(&line_of_the_sensors(report))?);
            let (calling, address, key) =
                (Arc::clone(&sensor), (*address).to_owned(), PathBuf::from(key));
            // While nobody answers, the measures wait here.
            thread::spawn(move || for_ever(&address, warn, || calling.deliver(&address, &key)));
            for number in 0..=u32::MAX {
                sensor.send(kind, &measure(number))?;
                thread::sleep(TIME_BETWEEN_MEASURES);
            }
        }
        ["show", address, key, prefix] => {
            let (line, mut screen) = (line_of_the_screens(report), Screen::default());
            for_ever(address, warn, || screen.show(&line, address, Path::new(key), prefix, show))
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn door(line: Line, address: &str, keys: &str) -> Result<Door, Box<dyn Error>> {
    let keys = PathBuf::from(keys);
    Ok(Door { line, listener: listen_on(address, &keys)?, keys })
}

/// Stands for your sensor: a temperature that goes up and down.
fn measure(number: u32) -> String {
    format!("{:.1}", 20.0 + 3.0 * (f64::from(number) / 10.0).sin())
}

#[cfg(test)]
#[path = "../shared/link_tests.rs"]
mod link_tests;
#[cfg(test)]
#[path = "../shared/sealed_tests.rs"]
mod sealed_tests;
#[cfg(test)]
mod tests;
