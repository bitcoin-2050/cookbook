//! Keeps the settings that the programs of a machine share: one changes a value, and the others have it at once.
//!
//! `settings-daemon serve <socket> <file>` keeps them, `settings-daemon set <socket> <name> <value>` changes one,
//! `settings-daemon get <socket> <name>` reads it, and `settings-daemon watch <socket> <name>` prints each new value.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod settings;
#[path = "../shared/socket.rs"]
mod socket;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use command_line::{print, show, warn};
use settings::{PATIENCE, Settings, UNKNOWN_VERSION, read, set, watch};
use socket::{Caller, in_words, open_door, serve};

const USAGE: &str =
    "give serve <socket> <file>, or set <socket> <name> <value>, or get|watch <socket> <name>";

fn main() -> ExitCode {
    command_line::ended("settings-daemon", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let call = |socket| Caller::new(Path::new(socket), Some(PATIENCE));
    match words.as_slice() {
        ["serve", socket, file] => {
            let settings = Arc::new(Settings::open(Path::new(file))?);
            let door = open_door(Path::new(socket))?;
            let looking = Arc::clone(&settings);
            thread::spawn(move || {
                looking.look_at_the_file(|mistake| {
                    warn(format_args!("{mistake}; until it is corrected, nothing changes"));
                })
            });
            serve(&door, "settings-daemon", || settings.clone())
        }
        ["set", socket, name, value] => set(&call(socket)?, name, value).map_err(in_words)?,
        ["get", socket, name] => {
            let setting = read(&call(socket)?, name, UNKNOWN_VERSION).map_err(in_words)?;
            if setting.version == 0 {
                return Err(format!("nobody has set {name}").into());
            }
            print(setting.value);
        }
        ["watch", socket, name] => {
            let trouble = |reason| warn(format_args!("{reason}: calling the daemon again"));
            watch(Path::new(socket), name, |value| show(value), trouble)
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
