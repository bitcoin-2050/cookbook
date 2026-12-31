//! What each program of this page does around its work: it reads its words, prints, and ends with an error that a person can read.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::Display;
use std::io::{self, Write};
use std::process::ExitCode;

/// The words after the name of the program.
pub fn arguments() -> Result<Vec<String>, String> {
    let words = std::env::args_os().skip(1);
    let read = words.map(|word| {
        word.into_string().map_err(|word| format!("{}: not written in UTF-8", word.display()))
    });
    let words: Result<Vec<String>, String> = read.collect();
    // With no word at all, each of these programs says how to call it: `--help` asks for the same.
    words.map(|words| if asks_for_help(&words) { Vec::new() } else { words })
}

fn asks_for_help(words: &[String]) -> bool {
    matches!(words.first().map(String::as_str), Some("--help" | "-h"))
}

/// Says the error in words. Scripts look at the code: 0 when all went well.
pub fn ended(program: &str, outcome: Result<(), Box<dyn Error>>) -> ExitCode {
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(usage) if is_asked_for_help() => {
            print(format_args!("{program}: {usage}"));
            ExitCode::SUCCESS
        }
        Err(error) => {
            warn(format_args!("{program}: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// Prints a line. Whoever reads us, `head` for example, may have left: the work goes on, and so does the verdict, that is in the code. A disk that is full
/// ends the program with an error.
pub fn print(line: impl Display) {
    stop_if_lost(write_line(&line));
}

/// The same for the name of a file, that need not be text.
pub fn print_bytes(line: &[u8]) {
    stop_if_lost(io::stdout().write_all(&[line, b"\n"].concat()));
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
    io::stdout().write_all(format!("{line}\n").as_bytes())
}

/// Says a trouble beside what the program prints. In one piece: several programs may write in one log.
pub fn warn(line: impl Display) {
    let _ = io::stderr().write_all(format!("{line}\n").as_bytes()); // nobody may be there to read it
}

/// `--help` or `-h`: what the program answers is then no failure, and goes where `less` and `grep` read.
fn is_asked_for_help() -> bool {
    std::env::args_os().nth(1).is_some_and(|word| word == "--help" || word == "-h")
}
