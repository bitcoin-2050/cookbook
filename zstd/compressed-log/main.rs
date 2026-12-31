//! Writes the log of any server, compressed as it comes, a file a day. You read it while the server runs.
//!
//! `my-server 2>&1 | compressed-log <folder>`, then `zstd -dc <folder>/*.zst` at any time.

use std::io::{self, BufRead, Read};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/days.rs"]
mod days;
mod log;

use command::{Outcome, run};
use log::CompressedLog;

/// A longer line is cut in two: one without an end would fill the memory.
const LONGEST_LINE_BYTES: u64 = 64 * 1024;

const USAGE: &str = "usage: my-server | compressed-log <folder>";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [folder] => write_log(io::stdin().lock(), Path::new(folder)),
        _ => Err(USAGE.into()),
    })
}

fn write_log(mut server: impl BufRead, folder: &Path) -> Outcome {
    let log =
        CompressedLog::start(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    loop {
        let mut line = Vec::new();
        server.by_ref().take(LONGEST_LINE_BYTES).read_until(b'\n', &mut line)?;
        if line.is_empty() {
            break; // the server has stopped
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        log.write_line(line);
    }
    Ok(log.close().map_err(|error| format!("{}: {error}", folder.display()))?)
}

#[cfg(test)]
mod tests;
