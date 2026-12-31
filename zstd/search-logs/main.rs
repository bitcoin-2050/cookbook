//! Prints the lines of compressed logs that hold a word, as `zstdgrep` does. It opens a little of each log at a time.
//!
//! `search-logs <word> <file.zst>…`. Its exit code is that of `grep`: 0 when it finds a line, 1 when there is none, 2 when a log does not open.

use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod search;

use command::{for_each, if_damaged, is_reader_gone, output, run, tell};
use search::{EndOfLog, search};

const USAGE: &str = "usage: search-logs <word> <file.zst>…";

const NOTHING_FOUND: u8 = 1;
const FAILED: u8 = 2;

fn main() -> ExitCode {
    let mut found_lines = None;
    let ended = run(USAGE, |arguments| {
        found_lines = Some(search_all(arguments)?);
        Ok(())
    });
    exit_code(ended == ExitCode::SUCCESS, found_lines)
}

/// `found_lines` is not known when something failed, for `--help`, or when whoever reads had enough.
fn exit_code(is_success: bool, found_lines: Option<u64>) -> ExitCode {
    match found_lines {
        Some(0) => ExitCode::from(NOTHING_FOUND),
        _ if is_success => ExitCode::SUCCESS,
        _ => ExitCode::from(FAILED),
    }
}

/// Gives the number of lines that hold the word.
fn search_all(arguments: &[OsString]) -> Result<u64, Box<dyn Error>> {
    let [word, logs @ ..] = arguments else {
        return Err(USAGE.into());
    };
    if logs.is_empty() {
        return Err("give the logs too: search-logs <word> <file.zst>…".into());
    }
    let mut found_lines = 0;
    // One log that does not open is told, and the others are searched.
    for_each(logs, |log| {
        found_lines += print_lines_of(Path::new(log), word.as_encoded_bytes())?;
        Ok(())
    })?;
    Ok(found_lines)
}

/// Gives their number.
fn print_lines_of(path: &Path, word: &[u8]) -> Result<u64, Box<dyn Error>> {
    let shown = path.display();
    let file = File::open(path).map_err(|error| format!("{shown}: {error}"))?;
    let mut output = output();
    let mut found_lines = 0;
    let end = search(file, word, |number, line| {
        found_lines += 1;
        write!(output, "{shown}:{number}: ")?;
        output.write_all(line)?;
        writeln!(output)
    });
    let end = match end {
        Err(error) if is_reader_gone(&error) => return Err(error.into()),
        end => end.map_err(|error| format!("{shown}: {}", if_damaged(error)))?,
    };
    output.flush()?;
    if end == EndOfLog::Cut {
        tell(format!("{shown}: the end is missing, still being written perhaps"));
    }
    Ok(found_lines)
}

#[cfg(test)]
mod tests;
