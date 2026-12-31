//! Stations that measure where the network comes and goes: each keeps its measures, packed, until the office has them. Nobody on the way reads
//! them, and nobody else can send some.
//!
//! `weather-stations new-keys <name>`: once for the office, and once for each station
//! `weather-stations office <address> <secret key> <folder of the keys of the stations> <folder>`
//! `weather-stations station <address of the office> <secret key> <public key of the office> <folder>`
//! `weather-stations show <folder of the office> <name of a station>`: its measures, as a table

use std::error::Error;
use std::io::{self, BufWriter, ErrorKind, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

mod batch;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/leftovers.rs"]
mod leftovers;
#[path = "../../p2p/shared/nodes.rs"]
mod nodes;
mod office;
mod station;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use batch::{Measure, PURPOSE, folder_for_us_alone};
use nodes::{end_with, note, print, words_of_the_command};
use office::{Missing, Office, show};
use station::{Station, measure_for_ever, send_for_ever};

const USAGE: &str = "usage: weather-stations new-keys <name>
       weather-stations office <address> <secret key> <folder of the keys of the stations> <folder>
       weather-stations station <address of the office> <secret key> <public key of the office> <folder>
       weather-stations show <folder of the office> <name of a station>";

fn main() -> ExitCode {
    let words = words_of_the_command();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            print(format_args!("{name}.secret: keep it here"));
            print(format_args!("{name}.public: for the other end, {}", fingerprint(&person.key)));
            Ok(())
        }
        ["office", address, secret, stations, folder] => {
            let stations = PeopleInFolder::new(Path::new(stations))?;
            let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, stations)?;
            let _held = folder_for_us_alone(Path::new(folder))?;
            let office = Office::in_folder(Path::new(folder));
            office.remove_leftovers()?;
            let listener =
                TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
            note(format_args!("waiting for the stations on {address}"));
            Ok(serve(&listener, &Arc::new(door), move |caller, station| {
                match station.and_then(|station| office.take_batches(station)) {
                    Ok(line) => note(line),
                    Err(error) => note(format_args!("{caller}: {error}")),
                }
            })?)
        }
        ["station", address, secret, office, folder] => {
            let _held = folder_for_us_alone(Path::new(folder))?;
            let station = Station {
                address: (*address).to_owned(),
                caller: Caller::new(PURPOSE, OwnKey::from_file(Path::new(secret))?),
                office: read_person(Path::new(office))?,
                folder: PathBuf::from(folder),
            };
            note("measuring: the first batch is ready in a minute");
            thread::spawn(move || send_for_ever(&station));
            // Whatever happens to the network, the measures go on.
            Ok(measure_for_ever(Path::new(folder), measure)?)
        }
        ["show", folder, name] => {
            let table = BufWriter::new(io::stdout().lock());
            match show(&Path::new(folder).join(name), table) {
                Ok(Missing { holes, damaged }) => {
                    for hole in holes {
                        writeln!(io::stderr(), "{name}: {hole}").ok(); // nobody may be reading
                    }
                    if damaged.is_empty() { Ok(()) } else { Err(damaged.join("\n").into()) }
                }
                // Whoever read us, `head` for example, has enough.
                Err(error) if is_broken_pipe(&*error) => Ok(()),
                Err(error) => Err(error),
            }
        }
        _ => Err(USAGE.into()),
    }
}

/// Stands for your instruments: a wind that is never still, a day that warms up and cools down.
fn measure(time_ms: i64) -> Measure {
    let second = time_ms / 1_000;
    let wind = 420 + (second % 40 - 20).abs() * 6 + trembling(time_ms, 60);
    let temperature = 850 - (second % 86_400 - 43_200).abs() / 60 + trembling(time_ms + 1, 2);
    let pressure = 101_325 - second % 3_600 / 90 + trembling(time_ms + 2, 1);
    [time_ms, wind, temperature, pressure]
}

/// From `-most` to `most`, without any order that a compressor could find.
fn trembling(seed: i64, most: i64) -> i64 {
    let mixed = seed.wrapping_mul(0x1E37_79B9_7F4A_7C15);
    let mixed = (mixed ^ (mixed >> 31)).wrapping_mul(0x3F58_476D_1CE4_E5B9);
    (mixed ^ (mixed >> 29)).rem_euclid(2 * most + 1) - most
}

fn is_broken_pipe(error: &(dyn Error + 'static)) -> bool {
    let error = error.downcast_ref::<io::Error>();
    error.is_some_and(|error| error.kind() == ErrorKind::BrokenPipe)
}

#[cfg(test)]
mod tests;
