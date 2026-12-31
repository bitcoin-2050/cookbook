//! flight-vault: the recordings of a fleet for thirty years, and ten minutes of one flight, with the proof that nothing in them has changed.
//!
//! flight-vault                             plays three flights, an inquiry twelve years later, and those who fear it
//! flight-vault new-airline <name>          `heron-air.secret`, for the safe, and `heron-air.public`, for everybody
//! flight-vault add     <vault> <airline.secret> <flight> <"2027-06-12 09:20"> <recording.csv>
//! flight-vault extract <vault> <airline.public> <flight> <"2027-06-12 09:22"> <minutes> <extract>
//! flight-vault open    <extract> <airline.public> <recording.csv>                 at the inquiry
//! flight-vault inspect <vault> <airline.public> [seal, or the file where it is]

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../../primitives/file-in-a-batch/batch.rs"]
mod batch;
#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
mod recording;
#[path = "../shared/seal.rs"]
mod seal;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
mod vault;
#[path = "../shared/workshop.rs"]
mod workshop;

use clock::{seconds_of, written};
use counted::counted;
use files::{Readers, read_small, write_new};
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use recording::Recording;
use seal::seal_from;
use vault::{Minutes, Vault, open_extract, write_extract};

const MOST_EXTRACT_BYTES: usize = 256 << 20;
const USAGE: &str = "usage: flight-vault
       flight-vault new-airline <name>
       flight-vault add     <vault> <airline.secret> <flight> <\"2027-06-12 09:20\"> <recording.csv>
       flight-vault extract <vault> <airline.public> <flight> <\"2027-06-12 09:22\"> <minutes> <extract>
       flight-vault open    <extract> <airline.public> <recording.csv>
       flight-vault inspect <vault> <airline.public> [seal, or the file where it is]";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-airline", name] => {
            keygen(Path::new(&format!("{name}.secret")), Path::new(&format!("{name}.public")))
        }
        ["add", folder, secret, flight, start, csv] => {
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let text = fs::read_to_string(csv).map_err(|error| format!("{csv}: {error}"))?;
            let recording = Recording::read(&text).map_err(|why| format!("{csv}, {why}"))?;
            let vault = Vault::at(Path::new(folder), &name_of_key(secret)?);
            let (_, seal) = vault.add(flight, seconds_of(start)?, &recording, &key)?;
            Ok(hex::encode(&seal))
        }
        ["extract", folder, public, flight, from, minutes, extract] => {
            let minutes = minutes.parse().map_err(|_| format!("{minutes}: a number of minutes"))?;
            let vault = Vault::at(Path::new(folder), &name_of_key(public)?);
            let key = read_public_key(Path::new(public))?;
            let text = vault.extract(flight, seconds_of(from)?, minutes, &key)?;
            write_extract(Path::new(extract), &text)?;
            Ok(format!("{extract}: {} bytes, to give with {public}", text.len()))
        }
        ["open", extract, public, csv] => {
            let text = String::from_utf8(read_small(Path::new(extract), MOST_EXTRACT_BYTES)?)?;
            let (airline, key) = (name_of_key(public)?, read_public_key(Path::new(public))?);
            let minutes = open_extract(&text, &airline, &key)?;
            let csv_text = minutes.recording.csv();
            write_new(Path::new(csv), Readers::Everybody, |file| {
                file.write_all(csv_text.as_bytes())
            })?;
            Ok(told(&minutes, &airline))
        }
        ["inspect", folder, public, ref seal @ ..] if seal.len() < 2 => {
            let kept = seal.first().map(|seal| seal_from(seal)).transpose()?;
            let vault = Vault::at(Path::new(folder), &name_of_key(public)?);
            let (good, faults) =
                vault.inspect(&read_public_key(Path::new(public))?, kept.as_ref())?;
            let told = format!("{} as recorded", counted(good, "flight"));
            if faults.is_empty() {
                Ok(told)
            } else {
                Err([vec![told], faults].concat().join("\n").into())
            }
        }
        _ => Err(USAGE.into()),
    }
}

/// `keys/heron-air.public` is the key of `heron-air`.
fn name_of_key(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    name.map(str::to_owned).ok_or_else(|| format!("{path}: this is no name of a key"))
}

fn told(minutes: &Minutes, airline: &str) -> String {
    let Minutes { flight, from_seconds, recording } = minutes;
    let seconds = counted(recording.seconds.len() as u64, "second");
    format!(
        "{seconds} of {} from {}, as {airline} recorded them",
        flight.name,
        written(*from_seconds)
    )
}
