//! Brings the logs of every machine into one folder, without a line lost or written twice, whatever stops on the way.
//!
//! `collect-logs try`: a machine that sends, one that collects, and somebody who holds the cable between them
//! `collect-logs new-key <folder> <machine>`: once for each machine that sends
//! `collect-logs collect <address> <folder of the keys> <folder of the logs>`: on the one that collects
//! `collect-logs send <address> <key> <log>`: on the others, for each log

extern crate alloc;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

#[path = "../shared/again.rs"]
mod again;
mod collector;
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
mod sender;
#[path = "../shared/session.rs"]
mod session;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use command_line::{note, print, warn};
use link::{listen_on, new_key_for};
use sender::Log;

const USAGE: &str = "give try, or new-key <folder> <machine>, \
                     or collect <address> <folder of the keys> <folder of the logs>, or send <address> <key> <log>";

fn main() -> ExitCode {
    command_line::run("collect-logs", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["try"] => demo::play()?.iter().for_each(print),
        ["new-key", folder, machine] => print(new_key_for(folder, machine)?),
        ["collect", address, keys, folder] => {
            let keys = Path::new(keys);
            let line = collector::line(Arc::new(warn));
            collector::serve(&line, &listen_on(address, keys)?, keys, Path::new(folder))?;
        }
        ["send", address, key, log] => {
            let line = collector::line(Arc::new(warn));
            let mut followed = Log::at(Path::new(log))?;
            again::for_ever(address, warn, || {
                let see = |bytes| note(format_args!("{log}: all of its {bytes} bytes are there"));
                sender::send(&line, address, Path::new(key), &mut followed, see)
            })
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
