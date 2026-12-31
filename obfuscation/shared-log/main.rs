//! A log that several programs write at once, masked, for lines that hold what strangers sent: an attack in it is a virus to an antivirus.
//!
//! `shared-log write <log>` adds the lines that it is given; `shared-log read <log>` prints them all. The key is beside the log, in `xor.dat`. If it is
//! lost, `shared-log find-key <log>` puts it back.

use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/key.rs"]
mod key;
mod log;
use counted::one_or_many;

use command::{Outcome, output, run, say, tell};
use log::{SharedLog, find_key, read_log};

/// A longer line is cut in two: one without an end would fill the memory.
const LONGEST_LINE_BYTES: u64 = 1024 * 1024;

const USAGE: &str = "usage: shared-log write|read|find-key <log>";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, path] if action == "write" => {
            let path = Path::new(path);
            add_lines(io::stdin().lock(), path)
                .map_err(|error| format!("{}: {error}", path.display()).into())
        }
        [action, path] if action == "read" => {
            let path = Path::new(path);
            let mut log = read_log(path).map_err(|error| format!("{}: {error}", path.display()))?;
            let mut output = output();
            io::copy(&mut log, &mut output)?;
            Ok(output.flush()?)
        }
        [action, path] if action == "find-key" => {
            let path = Path::new(path);
            find_key(path).map_err(|error| format!("{}: {error}", path.display()))?;
            say(format!("{} is back", path.with_file_name(key::KEY_FILE).display()));
            Ok(())
        }
        _ => Err(USAGE.into()),
    })
}

fn add_lines(mut lines: impl BufRead, path: &Path) -> Outcome {
    let log = SharedLog::open(path)?;
    let mut lost = 0;
    loop {
        let mut line = Vec::new();
        lines.by_ref().take(LONGEST_LINE_BYTES).read_until(b'\n', &mut line)?;
        if line.is_empty() {
            break;
        }
        let line = line.strip_suffix(b"\n").unwrap_or(&line);
        // The disk is full: the server that prints here goes on, and so does the log once there is room.
        let missing = format!("{} missing here", lines_are(lost));
        let added =
            if lost == 0 { log.add(line) } else { log.add_together(&[missing.as_bytes(), line]) };
        match added {
            Ok(()) => lost = 0,
            Err(error) => {
                if lost == 0 {
                    tell(format!("{}: {error}", path.display()));
                }
                lost += 1;
            }
        }
    }
    if lost == 0 { Ok(()) } else { Err(format!("{} missing at the end", lines_are(lost)).into()) }
}

fn lines_are(count: u64) -> String {
    one_or_many(count, "line is", "lines are")
}

#[cfg(test)]
mod tests;
