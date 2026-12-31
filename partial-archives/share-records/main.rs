//! Shares records between servers, says who has which, and moves as few as can be when a server comes or leaves.
//!
//! `share-records <list> start <server>…`, for servers that share their records already, by `number % 2` when there are two.
//! `share-records <list> add <server>`, `share-records <list> remove <server>`, `share-records <list> find <record>`. The list is a
//! file that the program makes and keeps; give a copy of it to each part of your product that looks for records.

use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod servers;
#[path = "../shared/whole_file.rs"]
mod whole_file;
use counted::counted;

use command_line::print;
use servers::{Moves, PARTS, Servers};

const USAGE: &str =
    "give the list, then start <server>…, or add <server>, or remove <server>, or find <record>";

fn main() -> ExitCode {
    command_line::ended("share-records", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (servers, moves) = match words.as_slice() {
        [list, "find", record] => {
            let servers = Servers::read(Path::new(list))?;
            print(servers.server_of(record).ok_or("there is no server yet")?);
            return Ok(());
        }
        [list, "start", names @ ..] => changed(list, |servers| servers.start(names))?,
        [list, "add", name] => changed(list, |servers| servers.add(name))?,
        [list, "remove", name] => changed(list, |servers| servers.remove(name))?,
        _ => return Err(USAGE.into()),
    };
    if moves.is_empty() {
        for (name, parts) in &servers.0 {
            print(format_args!("{name} has {}", listed(parts)));
        }
    }
    for ((from, to), parts) in &moves {
        print(format_args!("from {from} to {to}: {}", listed(parts)));
    }
    Ok(())
}

/// A slip in the name of the list would begin another one: it is told.
fn changed(
    list: &str,
    change: impl FnOnce(&mut Servers) -> Result<Moves, String>,
) -> Result<(Servers, Moves), Box<dyn Error>> {
    let is_new = !Path::new(list).exists();
    let changed = Servers::change(Path::new(list), change)?;
    if is_new {
        print(format_args!("{list}: a new list"));
    }
    Ok(changed)
}

/// `10 parts of 60: 41,43,…`
fn listed(parts: &BTreeSet<u16>) -> String {
    if parts.len() == usize::from(PARTS.get()) {
        return "everything".to_owned();
    }
    let numbers: Vec<String> = parts.iter().map(u16::to_string).collect();
    format!("{} of {PARTS}: {}", counted(numbers.len(), "part"), numbers.join(","))
}

#[cfg(test)]
mod tests;
