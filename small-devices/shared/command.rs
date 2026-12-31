//! What surrounds each program of this folder: its arguments, what it prints, and its errors, in words.

use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::process::ExitCode;

/// What a program has to say, line by line.
pub type Told = Result<Vec<String>, Box<dyn Error>>;

/// Gives its arguments to `program`, and prints what it says.
pub fn run(program: impl FnOnce(&[&str]) -> Told) -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let told = words_of(&arguments).and_then(|words| program(&words));
    match told {
        Ok(lines) => {
            say(&lines.join("\n"));
            ExitCode::SUCCESS
        }
        Err(usage) if is_asked_for_help() => {
            say(&usage.to_string());
            ExitCode::SUCCESS
        }
        Err(error) => {
            // In one piece: several programs may write in one log.
            io::stderr().write_all(format!("{error}\n").as_bytes()).ok();
            ExitCode::FAILURE
        }
    }
}

/// Whoever reads us may have enough, as `head` does: that is no failure.
pub fn say(line: &str) {
    writeln!(io::stdout(), "{line}").ok();
}

/// Before a long work, or before a key that would stay alone: this file must not be there yet.
#[allow(dead_code, reason = "some programs write no file")]
pub fn refuse_if_there(path: &str) -> Result<(), String> {
    match Path::new(path).symlink_metadata() {
        Ok(_) => Err(format!("{path}: {THERE_ALREADY}")),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{path}: {error}")),
    }
}

/// Writes a file that was not there: one that is may be the only copy of something.
#[allow(dead_code, reason = "some programs write no file")]
pub fn write_new(path: &str, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).map_err(|error| {
        if error.kind() == ErrorKind::AlreadyExists {
            return format!("{path}: {THERE_ALREADY}");
        }
        format!("{path}: {error}")
    })?;
    file.write_all(bytes).map_err(|error| {
        fs::remove_file(path).ok(); // a disk that is full: half a file would look like a whole one
        format!("{path}: {error}")
    })
}

const THERE_ALREADY: &str = "there is a file of this name already: take another name";

/// `1 day`, `2 days`.
#[allow(dead_code, reason = "some programs count nothing")]
pub fn counted(count: usize, what: &str) -> String {
    if count == 1 { format!("1 {what}") } else { format!("{count} {what}s") }
}

fn words_of(arguments: &[OsString]) -> Result<Vec<&str>, Box<dyn Error>> {
    let mut words = Vec::new();
    for (place, argument) in (1..).zip(arguments) {
        let word = argument.to_str().ok_or(format!("argument {place} is not in UTF-8"))?;
        if word.is_empty() {
            return Err(format!("argument {place} is empty").into());
        }
        words.push(word);
    }
    Ok(words)
}

/// `--help` or `-h`: what the program answers is then no failure, and goes where `less` and `grep` read.
fn is_asked_for_help() -> bool {
    std::env::args_os().nth(1).is_some_and(|word| word == "--help" || word == "-h")
}
