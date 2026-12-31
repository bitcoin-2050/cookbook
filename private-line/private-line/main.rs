//! Two programs of a shop that talk over the internet: nobody else reads what they say, and nobody else can ask.
//!
//! `private-line`: both at once, and everything that somebody on the way can try
//! `private-line new-keys <name>`: once for each program
//! `private-line warehouse <address> <secret key> <folder of those who may ask> <stock file>`
//! `private-line ask <address> <secret key> <public key of the warehouse> <item>`

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../shared/attacker.rs"]
mod attacker;
mod demonstration;
#[path = "../../p2p/shared/nodes.rs"]
mod nodes;
#[path = "../shared/on_screen.rs"]
mod on_screen;
#[path = "../shared/on_the_way.rs"]
mod on_the_way;
mod stock;

use nodes::{end_with, note, print, words_of_the_command};
use stock::{PURPOSE, answer, ask};

const USAGE: &str = "usage: private-line
       private-line new-keys <name>
       private-line warehouse <address> <secret key> <folder of those who may ask> <stock file>
       private-line ask <address> <secret key> <public key of the warehouse> <item>";

fn main() -> ExitCode {
    let arguments = words_of_the_command();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

fn run(arguments: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    match arguments {
        [] => demonstration::run()?.iter().for_each(print),
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            print(format_args!("{name}.secret: keep it here"));
            print(format_args!("{name}.public: for the other end, {}", fingerprint(&person.key)));
        }
        ["warehouse", address, secret, people, stock] => {
            let people = PeopleInFolder::new(Path::new(people))?;
            let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, people)?;
            let listener =
                TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
            note(format_args!("waiting for calls on {address}"));
            let stock = PathBuf::from(stock);
            serve(&listener, &Arc::new(door), move |caller, till| {
                match till.and_then(|till| answer(till, &stock)) {
                    Ok(asked) => note(asked),
                    Err(error) => note(format_args!("{caller}: {error}")),
                }
            })?;
        }
        ["ask", address, secret, warehouse, item] => {
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let warehouse = read_person(Path::new(warehouse))?;
            print(ask(address, &caller, &warehouse, item)?);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
