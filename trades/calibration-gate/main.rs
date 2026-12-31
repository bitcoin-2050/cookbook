//! calibration-gate: the calibration of a brake leaves only when two engineers out of three have signed it, and the controller checks that alone.
//!
//! calibration-gate                                    plays a workshop, a car, and somebody with the computer of one engineer
//! calibration-gate new-engineer <name>                `ana.secret`, that stays with Ana, and `ana.public`
//! calibration-gate team    <team.keys> <first.public> <second.public> <third.public>       once, for the factory
//! calibration-gate prepare <unit> <version> <calibration> <image>
//! calibration-gate sign    <image> <team.keys> <engineer.secret>
//! calibration-gate install <flash> <unit> <team.keys> <image>
//! calibration-gate start   <flash> <unit> <team.keys>

use std::error::Error;
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

mod calibration;
#[path = "../../shrincs/shared/command.rs"]
mod command;
mod controller;
mod demonstration;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/turn.rs"]
mod turn;

use calibration::{MOST_CALIBRATION_BYTES, NEEDED, Team, prepare, sign};
use controller::Controller;
use files::{Readers, named, read_small, replace, write_new};
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};

/// Three lines of 96 digits.
const MOST_TEAM_BYTES: usize = 400;
/// With its head and its signatures.
const MOST_IMAGE_BYTES: usize = MOST_CALIBRATION_BYTES + 20_000;
const USAGE: &str = "usage: calibration-gate
       calibration-gate new-engineer <name>
       calibration-gate team    <team.keys> <first.public> <second.public> <third.public>
       calibration-gate prepare <unit> <version> <calibration> <image>
       calibration-gate sign    <image> <team.keys> <engineer.secret>
       calibration-gate install <flash> <unit> <team.keys> <image>
       calibration-gate start   <flash> <unit> <team.keys>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-engineer", name] => {
            keygen(Path::new(&format!("{name}.secret")), Path::new(&format!("{name}.public")))
        }
        ["team", path, first, second, third] => {
            let mut lines = String::new();
            for public in [first, second, third] {
                lines = lines + &hex::encode(&read_public_key(Path::new(public))?) + "\n";
            }
            team_of(&lines).ok_or("one of these keys is there twice")?;
            write_file(path, lines.as_bytes())?;
            Ok(format!("{path}: three engineers, and {NEEDED} of them must sign"))
        }
        ["prepare", unit, version, content, image] => {
            let version = version.parse().ok().filter(|version| *version > 0);
            let version = version.ok_or("the version is a number, from 1 on")?;
            let content = read_small(Path::new(content), MOST_CALIBRATION_BYTES)?;
            write_file(image, &prepare(unit, version, &content)?)?;
            Ok(format!("{image}: version {version} for {unit}, {} bytes, to sign", content.len()))
        }
        ["sign", path, team, secret] => {
            let mut image = read_small(Path::new(path), MOST_IMAGE_BYTES)?;
            let team = read_team(team)?;
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let public = key.public_key().to_bytes();
            let engineer = team.iter().position(|one| *one == public);
            let engineer =
                engineer.ok_or_else(|| format!("{secret}: this key is not in the team"))?;
            sign(&mut image, &team, u8::try_from(engineer)?, &key)?;
            let written = replace(Path::new(path), Readers::Everybody, &image);
            written.map_err(|error| named(Path::new(path), &error))?;
            Ok(format!("{path}: signed by engineer {engineer}"))
        }
        ["install", flash, unit, team, image] => {
            let controller = Controller::new(Path::new(flash), unit, read_team(team)?)?;
            let version = controller.install(&read_small(Path::new(image), MOST_IMAGE_BYTES)?)?;
            Ok(format!("version {version} is installed"))
        }
        ["start", flash, unit, team] => {
            let controller = Controller::new(Path::new(flash), unit, read_team(team)?)?;
            Ok(controller.start(|calibration| {
                format!("version {}, {} bytes", calibration.version, calibration.content.len())
            })?)
        }
        _ => Err(USAGE.into()),
    }
}

fn read_team(path: &str) -> Result<Team, String> {
    let text = String::from_utf8(read_small(Path::new(path), MOST_TEAM_BYTES)?);
    let team = text.ok().and_then(|text| team_of(&text));
    team.ok_or_else(|| format!("{path}: a team is three different keys, a line of 96 digits each"))
}

/// Nothing when a key is there twice: one engineer would be two.
fn team_of(text: &str) -> Option<Team> {
    let keys: Option<Vec<_>> =
        text.lines().map(|line| hex::decode(line).ok()?.try_into().ok()).collect();
    let team: Team = keys?.try_into().ok()?;
    let [first, second, third] = &team;
    (first != second && second != third && first != third).then_some(team)
}

/// Never over another file: an image that was signed stays as it was signed.
fn write_file(path: &str, bytes: &[u8]) -> Result<(), String> {
    write_new(Path::new(path), Readers::Everybody, |file| file.write_all(bytes))
}
