//! ward-orders: a medicine that two doctors must agree on, that one pharmacy delivers once, and that can still be proved in twenty years.
//!
//! ward-orders                          plays a night in a hospital, and everything that somebody tries to get more morphine
//! ward-orders new-doctor <name>        `ana.secret`, and `ana.public` for the folder of the doctors
//! ward-orders new-pharmacy <name>      `pharmacy-b.secret`, and `pharmacy-b.public`
//! ward-orders write   <slip> <number> <pharmacy> <patient> <hours> <what to give>
//! ward-orders sign    <slip> <doctor.secret>
//! ward-orders deliver <slip> <doctors> <register> <pharmacy.public>
//! ward-orders close   <register> <pharmacy.secret>        each evening
//! ward-orders find    <slip> <register> <pharmacy.public>        years later

use std::error::Error;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../p521-schnorr/shared/command.rs"]
mod command;
#[path = "../shared/day_book.rs"]
mod day_book;
mod demonstration;
#[path = "../shared/evening.rs"]
mod evening;
#[path = "../../p521-schnorr/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../p521-schnorr/shared/keys.rs"]
mod keys;
mod orders;
mod pharmacy;
/// The key of the pharmacy, for its signed pages.
#[path = "../../shrincs/shared/keys.rs"]
mod register_keys;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[path = "../../p521-schnorr/shared/signing.rs"]
mod signing;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/whole_lines.rs"]
mod whole_lines;

use clock::now_seconds;
use evening::last_seal_again;
use files::{Readers, named, read_small, replace, write_new};
use orders::{Doctors, Order, Slip};
use pharmacy::{Pharmacy, find};

const SECONDS_IN_AN_HOUR: u64 = 3_600;
/// An order that waits longer than this is written again.
const MOST_HOURS: u64 = 72;
/// A slip has some hundred bytes: a film in its place is not read.
const MOST_SLIP_BYTES: usize = 8_192;
const USAGE: &str = "usage: ward-orders
       ward-orders new-doctor <name>
       ward-orders new-pharmacy <name>
       ward-orders write   <slip> <number> <pharmacy> <patient> <hours> <what to give>
       ward-orders sign    <slip> <doctor.secret>
       ward-orders deliver <slip> <doctors> <register> <pharmacy.public>
       ward-orders close   <register> <pharmacy.secret>
       ward-orders find    <slip> <register> <pharmacy.public>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-doctor", name] => {
            let [secret, public] = ["secret", "public"].map(|end| format!("{name}.{end}"));
            keys::make_keys(Path::new(&secret), Path::new(&public))?;
            Ok(format!("{secret}: for {name} alone\n{public}: for the folder of the doctors"))
        }
        ["new-pharmacy", name] => {
            let [secret, public] = ["secret", "public"].map(|end| format!("{name}.{end}"));
            register_keys::make_keys(Path::new(&secret), Path::new(&public))?;
            Ok(format!("{secret}: for the safe of the pharmacy\n{public}: for everybody"))
        }
        ["write", slip, number, pharmacy, patient, hours, give] => {
            let hours = hours.parse().ok().filter(|hours| (1..=MOST_HOURS).contains(hours));
            let hours =
                hours.ok_or_else(|| format!("an order is good for 1 to {MOST_HOURS} hours"))?;
            let order = Order {
                number: number.to_owned(),
                pharmacy: pharmacy.to_owned(),
                patient: patient.to_owned(),
                until_seconds: now_seconds()? / 60 * 60 + hours * SECONDS_IN_AN_HOUR,
                give: give.to_owned(),
            };
            let text = Slip::new(order)?.text();
            write_new(Path::new(slip), Readers::OwnerOnly, |file| {
                std::io::Write::write_all(file, text.as_bytes())
            })?;
            Ok(format!("{slip}: order {number}, to sign by two doctors"))
        }
        ["sign", path, secret] => {
            let mut slip = read_slip(path)?;
            let doctor = name_of_key(secret)?;
            slip.sign(&doctor, &keys::read_secret_key(Path::new(secret))?)?;
            let written = replace(Path::new(path), Readers::OwnerOnly, slip.text().as_bytes());
            written.map_err(|error| named(Path::new(path), &error))?;
            let Order { number, patient, give, .. } = slip.order;
            Ok(format!("{doctor} signs order {number}: {give}, for patient {patient}"))
        }
        ["deliver", slip, doctors, register, public] => {
            let slip = read_slip(slip)?;
            let doctors = Doctors::in_folder(Path::new(doctors))?;
            let key = register_keys::read_public_key(Path::new(public))?;
            let mut pharmacy = Pharmacy::open(Path::new(register), &name_of_key(public)?, &key)?;
            let approved = pharmacy.deliver(&slip, &doctors, now_seconds()?)?;
            Ok(format!("give {}: signed by {}", slip.order.give, approved.join(" and ")))
        }
        ["close", register, secret] => {
            let structure = register_keys::structure_of_keys()?;
            let key = register_keys::read_secret_key(Path::new(secret), structure)?;
            let (name, public) = (name_of_key(secret)?, key.public_key().to_bytes());
            let register = Path::new(register);
            let seal = Pharmacy::open(register, &name, &public)?.close_day(&key)?;
            let again = || {
                last_seal_again(
                    &mut io::stdout(),
                    register,
                    &name,
                    &public,
                    "nothing was delivered",
                )
            };
            Ok(hex::encode(&seal.ok_or_else(again)?))
        }
        ["find", slip, register, public] => {
            let key = register_keys::read_public_key(Path::new(public))?;
            let name = name_of_key(public)?;
            let (page, when) = find(Path::new(register), &name, &key, &read_slip(slip)?)?;
            Ok(format!("{name} delivered it on {when}: page {page}, signed"))
        }
        _ => Err(USAGE.into()),
    }
}

fn read_slip(path: &str) -> Result<Slip, String> {
    let bytes = read_small(Path::new(path), MOST_SLIP_BYTES)?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{path}: this is no text"))?;
    Slip::read(&text).map_err(|why| format!("{path}: {why}"))
}

/// `keys/ana.secret` is the key of `ana`.
fn name_of_key(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    name.map(str::to_owned).ok_or_else(|| format!("{path}: this is no name of a key"))
}
