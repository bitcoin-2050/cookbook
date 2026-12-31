//! Updates of a device: the maker signs an image, and the device installs it if the signature is good and the version newer.
//!
//! `device-update keygen <secret key> <public key>`: the keys of the maker, the same that `sign-files keygen` makes
//! `device-update pack <secret key> <image> <version> <days> <update> [model]`: the maker, who promises the next one within these days
//! `device-update install <public key> <update> <folder> [model]`: the device. The image goes in `<folder>/image`
//! `device-update check <public key> <folder> [model]`: the device, each time that it starts. An error when its image is not what the maker signed
//! `device-update look <folder>`: the device, each day. An error when its image was damaged, or once the next update should have come
//!
//! The model is a number, and says which of your products this is: 1 when you have one.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/kept.rs"]
mod kept;
#[path = "../shared/keys.rs"]
mod keys;
mod update;

use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use update::{Device, Release, SECONDS_IN_A_DAY, check, install, look, pack};

const USAGE: &str = "usage: device-update keygen <secret key> <public key>
       device-update pack <secret key> <image> <version> <days until the next one> <update> [model]
       device-update install <public key> <update> <folder> [model]
       device-update check <public key> <folder> [model]
       device-update look <folder>";
const MOST_DAYS: u64 = 3_650;
/// That of a maker who has one product, and gives no number.
const ONLY_MODEL: u32 = 1;

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [verb, secret, public] if verb == "keygen" => keygen(Path::new(secret), Path::new(public)),
        [verb, secret, image, version, days, update, model @ ..]
            if verb == "pack" && model.len() < 2 =>
        {
            let version = version.to_str().and_then(|version| version.parse().ok());
            let version = version.ok_or("the version is a whole number: 1, 2, 3")?;
            let days: Option<u64> = days.to_str().and_then(|days| days.parse().ok());
            let days = days.filter(|days| (1..=MOST_DAYS).contains(days)).ok_or_else(|| {
                format!("in how many days does the next update come? From 1 to {MOST_DAYS}")
            })?;
            let next_by = now()? + days * SECONDS_IN_A_DAY;
            let release = Release { model: read_model(model.first())?, version, next_by };
            let secret_key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            pack(&secret_key, Path::new(image), release, Path::new(update))?;
            Ok(format!("{}: version {version}, signed", update.display()))
        }
        [verb, public, update, folder, model @ ..] if verb == "install" && model.len() < 2 => {
            let public_key = read_public_key(Path::new(public))?;
            let model = read_model(model.first())?;
            let device = Device::at(Path::new(folder), model)?;
            let version = install(&public_key, Path::new(update), &device)?;
            Ok(format!("{}: version {version} is installed", folder.display()))
        }
        [verb, public, folder, model @ ..] if verb == "check" && model.len() < 2 => {
            let public_key = read_public_key(Path::new(public))?;
            let device = device_that_is_there(folder, read_model(model.first())?)?;
            let version = check(&public_key, &device);
            let version = version.map_err(|why| format!("{}: {why}", folder.display()))?;
            Ok(format!("{}: version {version}, as it was signed", folder.display()))
        }
        [verb, folder] if verb == "look" => {
            let looked = look(&device_that_is_there(folder, ONLY_MODEL)?, now()?);
            let of_the_device = |words: String| format!("{}: {words}", folder.display());
            Ok(looked.map(of_the_device).map_err(of_the_device)?)
        }
        _ => Err(USAGE.into()),
    }
}

fn read_model(word: Option<&OsString>) -> Result<u32, &'static str> {
    let Some(word) = word else { return Ok(ONLY_MODEL) };
    let model = word.to_str().and_then(|model| model.parse().ok());
    model.ok_or("the model is a whole number: 1, 2, 3")
}

/// A slip in the name of the folder makes no new device.
fn device_that_is_there(folder: &OsString, model: u32) -> Result<Device, String> {
    let folder = Path::new(folder);
    if !folder.is_dir() {
        return Err(files::named(folder, &"there is no device here"));
    }
    Device::at(folder, model)
}

/// In seconds since 1970, by the clock of this computer.
fn now() -> Result<u64, Box<dyn Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

#[cfg(test)]
mod tests;
