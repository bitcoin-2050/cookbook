//! Opens a door, starts a pump or stops a machine from afar: nobody else can, and nobody on the way learns what was asked.
//!
//! `remote-switch new-keys <name>`: once for the switch, and once for each person
//! `remote-switch serve <address> <secret key> <folder> <state file>`: the switch. `ana.public` in the folder lets Ana in
//! `remote-switch serve <address> <secret key> <folder> run <your command>…`: the same, and your command is given `on`, `off` or `state`
//! `remote-switch ask <address> <secret key> <public key of the switch> <on|off|state>`: a person

use std::error::Error;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_private_line::{
    Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../p2p/shared/nodes.rs"]
mod nodes;
#[path = "../../private-line/shared/on_screen.rs"]
mod on_screen;
mod switch;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use nodes::{end_with, note, print, words_of_the_command};
use switch::{Order, PURPOSE, Switch, Target, ask};

const USAGE: &str = "usage: remote-switch new-keys <name>
       remote-switch serve <address> <secret key> <folder> <state file>
       remote-switch serve <address> <secret key> <folder> run <your command>…
       remote-switch ask <address> <secret key> <public key of the switch> <on|off|state>";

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
        }
        ["serve", address, secret, people, target @ ..] => {
            let target = match target {
                [state_file] => Target::File(PathBuf::from(state_file)),
                ["run", command @ ..] => {
                    Target::Command(command.iter().map(|word| (*word).to_owned()).collect())
                }
                _ => return Err("give the file of the state, or run and your command".into()),
            };
            target.check()?;
            let people = PeopleInFolder::new(Path::new(people))?;
            let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, people)?;
            let listener =
                TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
            note(format_args!("waiting for orders on {address}"));
            let switch = Switch::new(target);
            serve(&listener, &Arc::new(door), move |caller, person| match person {
                Ok(person) => switch.obey(person, note),
                Err(error) => note(format_args!("{caller}: {error}")),
            })?;
        }
        ["ask", address, secret, switch, order] => {
            let order = Order::called(order)?;
            let switch = read_person(Path::new(switch))?;
            print(ask(address, Path::new(secret), &switch, order)?);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
