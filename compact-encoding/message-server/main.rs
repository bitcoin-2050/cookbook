//! A few values shared by several servers, over the internet. The recipe is in `messages.rs`, `values.rs` and `talk.rs`.
//!
//! `message-server`: two servers that share a value, and somebody who attacks the line
//! `message-server new-keys <name>`: once for the server, and once for each program that asks
//! `message-server serve <address> <secret key> <folder of those who may ask> <file of the values>`
//! `message-server ask <address> <secret key> <public key of the server> get <name> | set <name> <value> | remove <name> | all`

use on_screen::on_screen;
use std::error::Error;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use bitcoin2050_private_line::{
    CallError, Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../shared/command.rs"]
mod command;
mod demonstration;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod messages;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[path = "../../private-line/shared/on_screen.rs"]
mod on_screen;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
mod talk;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
mod values;

use messages::Entry;
use talk::{Client, PURPOSE, answer_all};
use values::Values;

const USAGE: &str = "usage: message-server [new-keys <name> | serve <address> <secret key> <folder of those who may ask> <file of the \
                     values> | ask <address> <secret key> <public key of the server> get <name> | … set <name> <value> | … remove <name> \
                     | … all]";

const NO_VALUE: &str = "no value has this name";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["--help" | "-h", ..] => command::say(USAGE),
        [] => command::say(demonstration::run()?.join("\n")),
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            command::say(format!("{name}.secret: keep it on its computer"))?;
            command::say(format!("{name}.public: {}", fingerprint(&person.key)))
        }
        ["serve", address, secret, people, file] => {
            serve_values(address, Path::new(secret), Path::new(people), Path::new(file))
        }
        ["ask", address, secret, server, request @ ..] => {
            let caller = Caller::new(PURPOSE, OwnKey::from_file(Path::new(secret))?);
            let mut client = Client::new(address, caller, read_person(Path::new(server))?);
            match request {
                ["get", name] => {
                    let entry = client.get(name)?.filter(is_there).ok_or(NO_VALUE)?;
                    command::say(on_screen(entry.value))
                }
                ["remove", name] => {
                    let entry = client.get(name)?.filter(is_there).ok_or(NO_VALUE)?;
                    client.remove(name, entry.change)?;
                    command::say(format!("{name}: removed"))
                }
                ["set", name, value] => {
                    let seen = client.get(name)?.map_or(0, |entry| entry.change);
                    command::say(on_screen(client.set(name, value, seen)?.value))
                }
                ["all"] => {
                    let entries = client.all()?.into_iter().filter(is_there);
                    entries.map(|entry| line_of(&entry)).try_for_each(command::say)
                }
                _ => Err("ask for get <name>, set <name> <value>, remove <name>, or all".into()),
            }
        }
        _ => Err(USAGE.into()),
    }
}

/// One that was removed is empty.
fn is_there(entry: &Entry) -> bool {
    !entry.value.is_empty()
}

/// Another program wrote it, and it may hold what erases a screen.
fn line_of(entry: &Entry) -> String {
    let Entry { name, value, change, .. } = entry;
    format!("{}, change {change}", on_screen(format!("{name}: {value}")))
}

fn serve_values(
    address: &str,
    secret: &Path,
    people: &Path,
    file: &Path,
) -> Result<(), Box<dyn Error>> {
    let values = Mutex::new(Values::open(file)?);
    let list = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(people)?)?;
    let list = Arc::new(list);
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::say(format!("waiting for questions on {}", listener.local_addr()?))?;
    let log = |line: &str| {
        command::say(line).unwrap_or_else(|error| drop(writeln!(io::stderr(), "{line}: {error}")));
    };
    let own_list = Arc::clone(&list);
    Ok(serve(&listener, &list, move |from, line| {
        match line.and_then(|line| answer_all(line, &own_list, &values, log)) {
            Err(error) if error != CallError::HungUp => log(&format!("{from}: {error}")),
            _ => {}
        }
    })?)
}

#[cfg(test)]
mod tests;
