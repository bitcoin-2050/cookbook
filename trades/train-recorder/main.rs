//! train-recorder: what happened on board a train, in signed pages that three parties can check without believing one another.
//!
//! train-recorder                              plays a week, a signal passed at danger, and those who would rather that it had not been
//! train-recorder new-keys <train>             `train-407.secret`, for the recorder, and `train-407.public`, for everybody else
//! train-recorder note    <folder> <train> <ordinary, or emergency> <text>
//! train-recorder close   <folder> <train.secret>             each evening. Gives the seal of the page, for somebody else to keep
//! train-recorder inquire <folder> <train.public> [seal]      every page, and the seal that you kept, or the file where it is
//! train-recorder around  <folder> <train.public> <"2027-03-03 14:32"> <minutes>

use std::error::Error;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/day_book.rs"]
mod day_book;
#[cfg(test)]
#[path = "../shared/day_book_tests.rs"]
mod day_book_tests;
mod demonstration;
#[path = "../shared/evening.rs"]
mod evening;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
#[cfg(all(test, unix))]
#[path = "../shared/little_room.rs"]
mod little_room;
mod recorder;
#[path = "../shared/seal.rs"]
mod seal;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[cfg(test)]
#[path = "../shared/signed_pages_tests.rs"]
mod signed_pages_tests;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/whole_lines.rs"]
mod whole_lines;
#[cfg(test)]
#[path = "../shared/whole_lines_tests.rs"]
mod whole_lines_tests;
#[path = "../shared/workshop.rs"]
mod workshop;

use clock::now_seconds;
use counted::counted;
use evening::last_seal_again;
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use recorder::{Finding, Kind, Recorder, around, inquire};
use seal::seal_from;

const USAGE: &str = "usage: train-recorder
       train-recorder new-keys <train>
       train-recorder note    <folder> <train> <ordinary, or emergency> <text>
       train-recorder close   <folder> <train.secret>
       train-recorder inquire <folder> <train.public> [seal, or the file where it is]
       train-recorder around  <folder> <train.public> <\"2027-03-03 14:32\"> <minutes>";

fn main() -> ExitCode {
    command::answer(run)
}

/// Opens the recorder, and shows the half of a line that was behind it: an event may have been in it.
fn open(folder: &str, train: &str) -> Result<Recorder, String> {
    let recorder = Recorder::open(Path::new(folder), train)?;
    evening::tell_half_a_line(recorder.half_line());
    Ok(recorder)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-keys", train] => {
            keygen(Path::new(&format!("{train}.secret")), Path::new(&format!("{train}.public")))
        }
        ["note", folder, train, kind, text] => {
            let kind = Kind::of(kind).ok_or(USAGE)?;
            let mut recorder = open(folder, train)?;
            let now = now_seconds()?;
            recorder.note(now, kind, text)?;
            let late = recorder.late_close(now).map(|late| format!("\n{late}"));
            Ok(format!("noted: {text}{}", late.unwrap_or_default()))
        }
        ["close", folder, secret] => {
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let name = name_of_key(secret)?;
            let seal = open(folder, &name)?.close_day(&key)?;
            let public = key.public_key().to_bytes();
            let again = || {
                last_seal_again(
                    &mut io::stdout(),
                    Path::new(folder),
                    &name,
                    &public,
                    "nothing happened",
                )
            };
            Ok(hex::encode(&seal.ok_or_else(again)?))
        }
        ["inquire", folder, public, ref seal @ ..] if seal.len() < 2 => {
            let kept = seal.first().map(|seal| seal_from(seal)).transpose()?;
            let (train, key) = (name_of_key(public)?, read_public_key(Path::new(public))?);
            let finding = inquire(Path::new(folder), &train, &key, kept.as_ref())?;
            let told = told(&finding);
            if finding.faults.is_empty() { Ok(told) } else { Err(told.into()) }
        }
        ["around", folder, public, moment, minutes] => {
            let minutes = minutes.parse().map_err(|_| format!("{minutes}: a number of minutes"))?;
            let (train, key) = (name_of_key(public)?, read_public_key(Path::new(public))?);
            let (mut lines, unread) = around(Path::new(folder), &train, &key, moment, minutes)?;
            if lines.is_empty() {
                lines.push("nothing was noted then".to_owned());
            }
            lines.extend(unread.iter().map(|why| format!("{why}: these minutes may be in it")));
            if unread.is_empty() { Ok(lines.join("\n")) } else { Err(lines.join("\n").into()) }
        }
        _ => Err(USAGE.into()),
    }
}

/// `keys/train-407.public` is the key of `train-407`.
fn name_of_key(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    name.map(str::to_owned).ok_or_else(|| format!("{path}: this is no name of a key"))
}

fn told(finding: &Finding) -> String {
    let Finding { good_pages, events, emergencies, faults } = finding;
    let mut lines = vec![format!(
        "{} read, {}, {emergencies} of them urgent",
        counted(*good_pages, "good page"),
        counted(*events, "event")
    )];
    lines.extend(faults.iter().cloned());
    lines.join("\n")
}
