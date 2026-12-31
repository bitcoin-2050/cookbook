//! One program keeps the stock of a shop, and the others ask it, from their own machines: how many are left, take two.
//!
//! `stock-service try`: the stock, a web site, and somebody who holds the cable between them
//! `stock-service new-key <folder> <name>`: once for each machine that asks
//! `stock-service serve <address> <folder of the keys> <stock.txt>`
//! `stock-service count <address> <key> <product>`
//! `stock-service add <address> <key> <number of the delivery> <product>=<count>…`
//! `stock-service take <address> <key> <number of the order> <product>=<count>…`

extern crate alloc;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

#[path = "../shared/command_line.rs"]
mod command_line;
mod demo;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/intruder.rs"]
mod intruder;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/link.rs"]
mod link;
#[path = "../shared/sealed.rs"]
mod sealed;
mod service;
#[path = "../shared/session.rs"]
mod session;
mod stock;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use command_line::{print, warn};
use link::{listen_on, new_key_for};
use stock::Stock;

const USAGE: &str = "give try, or new-key <folder> <name>, or serve <address> <folder of the keys> <stock.txt>, \
                     or count <address> <key> <product>, or add|take <address> <key> <number> <product>=<count>…";

fn main() -> ExitCode {
    command_line::run("stock-service", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["try"] => demo::play()?.iter().for_each(print),
        ["new-key", folder, name] => print(new_key_for(folder, name)?),
        ["serve", address, keys, file] => {
            let keys = Path::new(keys);
            let (listener, stock) = (listen_on(address, keys)?, Stock::open(Path::new(file))?);
            service::serve(&service::line(Arc::new(warn)), &listener, keys, stock)
        }
        [order @ ("count" | "add" | "take"), address, key, rest @ ..] if !rest.is_empty() => {
            let question = [&[*order], rest].concat();
            let line = service::line(Arc::new(warn));
            print(service::ask(&line, address, Path::new(key), &question)??);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
