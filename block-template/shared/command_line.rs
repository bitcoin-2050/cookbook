//! What each program of this page does around its work: it reads its words, and ends with an error that a person can read.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::{self, Write};
use std::process::ExitCode;

/// The words after the name of the program.
pub fn arguments() -> Result<Vec<String>, String> {
    let words = std::env::args_os().skip(1);
    let read = words.map(|word| {
        word.into_string().map_err(|word| format!("{}: not written in UTF-8", word.display()))
    });
    read.collect()
}

/// Where the answer goes. Whoever reads us, `head` for example, may leave before its end: what comes next is written nowhere, and the work goes on, since
/// the verdict is in the code. A disk that is full is an error. A long list goes to `io::stdout()`, and stops there.
pub fn screen() -> impl Write {
    Screen
}

struct Screen;

impl Screen {
    fn unless_nobody_reads<Done>(written: io::Result<Done>, done: Done) -> io::Result<Done> {
        match written {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(done),
            written => written,
        }
    }
}

impl Write for Screen {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        Self::unless_nobody_reads(io::stdout().write(bytes), bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Self::unless_nobody_reads(io::stdout().flush(), ())
    }
}

/// Says the error in words. Scripts look at the code: 0 when all went well.
pub fn ended(program: &str, outcome: Result<(), Box<dyn Error>>) -> ExitCode {
    ended_with(program, outcome, ExitCode::FAILURE)
}

/// The same, for a program that says something else with the code 1.
pub fn ended_with(
    program: &str,
    outcome: Result<(), Box<dyn Error>>,
    failure: ExitCode,
) -> ExitCode {
    match outcome {
        Err(usage) if is_asked_for_help() => {
            writeln!(io::stdout(), "{usage}").ok(); // whoever reads it may have enough
            ExitCode::SUCCESS
        }
        // Whoever read a long list, `head` for example, has enough.
        Err(error) if !is_closed_pipe(error.as_ref()) => {
            // In one piece: several programs may write in one log.
            io::stderr().write_all(format!("{program}: {error}\n").as_bytes()).ok();
            failure
        }
        _ => ExitCode::SUCCESS,
    }
}

fn is_closed_pipe(error: &(dyn Error + 'static)) -> bool {
    let error = error.downcast_ref::<io::Error>();
    error.is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
}

/// `--help` or `-h`: what the program answers is then no failure, and goes where `less` and `grep` read.
fn is_asked_for_help() -> bool {
    std::env::args_os().nth(1).is_some_and(|word| word == "--help" || word == "-h")
}
