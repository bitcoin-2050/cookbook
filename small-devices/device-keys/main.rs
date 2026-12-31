//! The keys of your devices: one for each, to put in it by cable, and to throw away when it is lost.
//!
//! `device-keys new <folder> <device>`: makes the key of a device
//! `device-keys list <folder>`: the devices that may speak to you
//! `device-keys forget <folder> <device>`: a device that was lost or stolen
//! `device-keys try <folder>`: a gate that is stolen, and the one that takes its place, with their files in this folder

extern crate alloc;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/sealed.rs"]
mod sealed;

use command::{Told, say};
use key_files::{KeptLine, forget_key, make_folder, new_key, read_key};
use sealed::{Direction, Nowhere, Opener, PairingKey, Saved, Sealer};

const ENDING: &str = "key";
/// Of a gate that speaks some times a day.
const MESSAGES_PER_KEY: u32 = 1;

fn main() -> ExitCode {
    command::run(run)
}

fn run(words: &[&str]) -> Told {
    match words {
        ["new", folder, device] => {
            let path = key_file(folder, device)?;
            make_folder(Path::new(folder)).map_err(|error| format!("{folder}: {error}"))?;
            new_key(&path)?;
            let path = path.display();
            Ok(vec![format!("{path}: put it in {device} by cable, then keep it here")])
        }
        ["list", folder] => {
            let Listed { devices, faults } = devices(folder)?;
            if !faults.is_empty() {
                for device in &devices {
                    say(device);
                }
                return Err(faults.join("\n").into());
            }
            Ok(if devices.is_empty() { vec![format!("{folder}: no device")] } else { devices })
        }
        ["forget", folder, device] => {
            forget_key(&key_file(folder, device)?)?;
            Ok(vec![format!(
                "{device}: forgotten. Start your program again: nothing that has its key passes any more"
            )])
        }
        ["try", folder] => a_gate_is_stolen(folder),
        _ => Err("usage: device-keys new <folder> <device> | list <folder> | forget <folder> <device> | try <folder>"
            .into()),
    }
}

/// Your program, for one device whose keys go forward.
struct Home {
    opener: Opener,
    kept: KeptLine,
}

impl Home {
    /// When it starts, for the first time or not: the pairing key is in its file, and what came already is written beside it.
    fn start(key_file: &Path) -> Result<Self, Box<dyn Error>> {
        let (saved, kept) = KeptLine::beside(key_file, Direction::FromDevice, MESSAGES_PER_KEY)?;
        Ok(Self { opener: Opener::at_home(saved), kept })
    }

    /// What the device says, once.
    fn take(&mut self, message: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        let content = self.opener.open(message)?;
        // Write it in your database here. `answer` then writes in `kept` that it came, before it gives the answer to send.
        let _answer = self.opener.answer(b"", &mut self.kept)?;
        Ok(content)
    }
}

/// A thief takes the gate, with its key. Another gate gets the same name.
fn a_gate_is_stolen(folder: &str) -> Told {
    let key_file = key_file(folder, "gate")?;
    make_folder(Path::new(folder)).map_err(|error| format!("{folder}: {error}"))?;
    let mut stolen = Sealer::new(first_key(&new_key(&key_file)?)?, Nowhere);
    for _ in 0..3 {
        Home::start(&key_file)?.take(&stolen.seal(b"closed")?)?;
    }
    let mut told = vec![
        "3 messages of the gate are taken, and your program starts again before each".to_owned(),
    ];

    forget_key(&key_file)?;
    let mut new_gate = Sealer::new(first_key(&new_key(&key_file)?)?, Nowhere);
    let mut home = Home::start(&key_file)?;
    told.push(
        "the gate is stolen: you forget it, and pair another one under the same name".to_owned(),
    );
    for (who, message) in [
        ("the thief says", stolen.seal(b"open")?),
        ("the new gate says", new_gate.seal(b"closed")?),
    ] {
        let verdict = match home.take(&message) {
            Ok(content) => String::from_utf8(content)?,
            Err(refusal) => format!("refused, {refusal}"),
        };
        told.push(format!("{who}: {verdict}"));
    }
    drop(home);
    forget_key(&key_file)?;
    Ok(told)
}

fn first_key(key: &PairingKey) -> Result<Saved, &'static str> {
    key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")
}

/// What is in a folder of keys.
#[derive(Default)]
struct Listed {
    devices: Vec<String>,
    /// The files that are no key: one of them does not hide the others.
    faults: Vec<String>,
}

fn devices(folder: &str) -> Result<Listed, Box<dyn Error>> {
    let mut listed = Listed::default();
    for entry in fs::read_dir(folder).map_err(|error| format!("{folder}: {error}"))? {
        let path = entry?.path();
        if path.extension().is_none_or(|ending| ending != ENDING) {
            continue;
        }
        match read_key(&path) {
            Ok(_) => {
                let name = path.file_stem().unwrap_or_default();
                listed.devices.push(name.to_string_lossy().into_owned());
            }
            Err(error) => listed.faults.push(error.to_string()),
        }
    }
    listed.devices.sort();
    listed.faults.sort();
    Ok(listed)
}

/// A name that stays in the folder.
fn key_file(folder: &str, device: &str) -> Result<PathBuf, String> {
    let is_good = |letter: char| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_';
    if device.is_empty() || !device.chars().all(is_good) {
        return Err(format!("{device:?}: a name takes letters, digits, - and _"));
    }
    if device.starts_with('-') {
        // Somebody asks for help with `-h`: a device of this name would be there from then on.
        return Err(format!("{device:?}: a name starts with a letter, a digit or _"));
    }
    Ok(Path::new(folder).join(format!("{device}.{ENDING}")))
}

#[cfg(test)]
mod tests;
