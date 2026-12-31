//! What each program of this page does around its work: it reads its words, prints, and ends with an error that a person can read.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::Display;
use std::io::{self, Write};
use std::process::ExitCode;

/// Gives the program its words, or answers `--help` with `usage`. An error is said in words, and scripts look at the code: 0 when all went
/// well.
pub fn run(
    program: &str,
    usage: &str,
    act: impl FnOnce(&[&str]) -> Result<(), Box<dyn Error>>,
) -> ExitCode {
    let outcome = arguments().map_err(Into::into).and_then(|words| {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        if matches!(words.as_slice(), ["--help" | "-h", ..]) {
            print(format_args!("{program}: {usage}"));
            return Ok(());
        }
        act(&words)
    });
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            warn(format_args!("{program}: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// The words after the name of the program.
fn arguments() -> Result<Vec<String>, String> {
    let words = std::env::args_os().skip(1);
    let read = words.map(|word| {
        word.into_string().map_err(|word| format!("{}: not written in UTF-8", word.display()))
    });
    read.collect()
}

/// Prints a line. Whoever reads us, `head` for example, may have left: the work goes on, and so does the verdict, that is in the code. A disk that is full
/// ends the program with an error.
pub fn print(line: impl Display) {
    stop_if_lost(write_line(&line));
}

/// Prints a line of a list that is long, or that never ends. Whoever reads us, `head` for example, may have enough: that is the end, and not a failure.
pub fn show(line: impl Display) {
    match write_line(&line) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => std::process::exit(0),
        written => stop_if_lost(written),
    }
}

/// A line of the journal of a service. Nobody may be there to read it, and its disk may be full: the service goes on.
pub fn note(line: impl Display) {
    match write_line(&line) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            warn(format_args!("this line could not be written: {error}"));
        }
        _ => {}
    }
}

fn stop_if_lost(written: io::Result<()>) {
    match written {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            warn(format_args!("this line could not be written: {error}"));
            std::process::exit(1);
        }
        _ => {}
    }
}

fn write_line(line: &impl Display) -> io::Result<()> {
    writeln!(io::stdout(), "{}", harmless(line))
}

/// Says a trouble beside what the program prints. In one piece: several programs may write in one log.
pub fn warn(line: impl Display) {
    let line = harmless(&line) + "\n";
    let _ = io::stderr().write_all(line.as_bytes()); // nobody may be there to read it
}

/// The words may come from somebody else: a letter that moves the cursor or clears the screen is not for our terminal.
pub fn harmless(line: &impl Display) -> String {
    line.to_string().replace(char::is_control, " ")
}
