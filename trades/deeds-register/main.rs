//! deeds-register: an office receives acts every day, and somebody will ask for one of them in a hundred years.
//!
//! deeds-register                             plays three deposits, fifty years, an heir and an archivist
//! deeds-register new-office <name>           `mill-road.secret`, for the safe, and `mill-road.public`, for everybody
//! deeds-register add    <register> <office.secret> <folder of the acts>
//! deeds-register line   <register> <office.public> <page>            to publish, the same day
//! deeds-register copy   <register> <office.public> <page> <act> <copy>
//! deeds-register verify <act> <copy> <office.public>                 by anybody, anywhere
//! deeds-register inspect <register> <office.public>                   once a year
//! deeds-register renew  <register> <office.public> <up to page>      the day when SHA-256 grows old

use std::error::Error;
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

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
#[cfg(test)]
#[path = "../../primitives/shared/python.rs"]
mod python;
mod register;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/workshop.rs"]
mod workshop;

use clock::{now_seconds, written_day};
use counted::counted;
use files::{Readers, read_small, write_new};
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use register::{Certified, Register, verify};

const MOST_COPY_BYTES: usize = 64 << 10;
const USAGE: &str = "usage: deeds-register
       deeds-register new-office <name>
       deeds-register add    <register> <office.secret> <folder of the acts>
       deeds-register line   <register> <office.public> <page>
       deeds-register copy   <register> <office.public> <page> <act> <copy>
       deeds-register verify <act> <copy> <office.public>
       deeds-register inspect <register> <office.public>
       deeds-register renew  <register> <office.public> <up to page>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-office", name] => {
            keygen(Path::new(&format!("{name}.secret")), Path::new(&format!("{name}.public")))
        }
        ["add", folder, secret, acts] => {
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let register = Register::at(Path::new(folder), &name_of_key(secret)?);
            let (page, deposit) =
                register.add(Path::new(acts), &written_day(now_seconds()?), &key)?;
            Ok(format!("page {page}: {}", counted(deposit.acts as u64, "act")))
        }
        ["line", folder, public, page] => {
            let (register, key) = open(folder, public)?;
            Ok(register.deposit(number(page)?, &key)?.line.to_string())
        }
        ["copy", folder, public, page, act, copy] => {
            let (register, key) = open(folder, public)?;
            let page = number(page)?;
            register.deposit(page, &key)?;
            let text = register.certify(page, act)?;
            write_new(Path::new(copy), Readers::Everybody, |file| file.write_all(text.as_bytes()))?;
            Ok(format!("{copy}: to give with {act}"))
        }
        ["verify", act, copy, public] => {
            let text = String::from_utf8(read_small(Path::new(copy), MOST_COPY_BYTES)?)?;
            let (office, key) = (name_of_key(public)?, read_public_key(Path::new(public))?);
            Ok(told(&verify(Path::new(act), &text, &office, &key)?, &office))
        }
        ["inspect", folder, public] => {
            let (register, key) = open(folder, public)?;
            let (acts, faults) = register.inspect(&key)?;
            let good = format!("{} as they were received", counted(acts, "act"));
            if faults.is_empty() {
                Ok(good)
            } else {
                Err([vec![good], faults].concat().join("\n").into())
            }
        }
        ["renew", folder, public, page] => {
            let (register, key) = open(folder, public)?;
            let (_, faults) = register.inspect(&key)?;
            if !faults.is_empty() {
                return Err(format!("look at this first: {}", faults.join("; ")).into());
            }
            Ok(register.renewal(number(page)?)?)
        }
        _ => Err(USAGE.into()),
    }
}

fn open(folder: &str, public: &str) -> Result<(Register, Vec<u8>), String> {
    let key = read_public_key(Path::new(public))?.to_vec();
    Ok((Register::at(Path::new(folder), &name_of_key(public)?), key))
}

fn number(text: &str) -> Result<u64, String> {
    text.parse().map_err(|_| format!("{text}: the number of a page is expected"))
}

/// `keys/mill-road.public` is the key of `mill-road`.
fn name_of_key(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    name.map(str::to_owned).ok_or_else(|| format!("{path}: this is no name of a key"))
}

fn told(certified: &Certified, office: &str) -> String {
    let Certified { day, page, place } = certified;
    format!("received by {office} on {day}: act {place}, page {page}")
}
