//! Keeps a large file in memory, and answers the programs that need a few of its lines: none of them reads it any more.
//!
//! `ask-table serve <socket> <file>`, then `ask-table find <socket> <start of the lines>` as often as you like.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/socket.rs"]
mod socket;
mod table;
use counted::counted;

use command_line::{note, print, print_bytes, warn};
use socket::{Caller, in_words, open_door, serve};
use table::{Table, find};

const USAGE: &str = "give serve <socket> <file>, or find <socket> <start of the lines>";
const PATIENCE: Duration = Duration::from_secs(10);

fn main() -> ExitCode {
    command_line::ended("ask-table", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["serve", socket, file] => {
            let table = Arc::new(Table::open(Path::new(file))?);
            let door = open_door(Path::new(socket))?;
            print(format_args!("{file}: {} in memory", counted(table.count(), "line")));
            let looking = Arc::clone(&table);
            thread::spawn(move || {
                looking.keep_up_to_date(|read| match read {
                    Ok(count) => note(format_args!("read again: {}", counted(count, "line"))),
                    Err(error) => warn(format_args!("the lines of before stay: {error}")),
                })
            });
            serve(&door, "ask-table", || table.clone());
        }
        ["find", socket, start] => {
            let table = Caller::new(Path::new(socket), Some(PATIENCE))?;
            if find(&table, start, print_bytes).map_err(in_words)? == 0 {
                return Err(format!("no line starts with {start}").into());
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
