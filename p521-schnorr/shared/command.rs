//! What is around each program of this page: its arguments, what it prints, its exit code.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ffi::OsString;
use std::fmt::Display;
use std::io::{self, ErrorKind, Write};
use std::process::ExitCode;

/// Prints what `run` answers. A refusal goes to the standard error, and the exit code is then 1.
pub fn answer(run: impl FnOnce(&[OsString]) -> Result<String, Box<dyn Error>>) -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let asks_for_help = arguments.first().is_some_and(|first| first == "--help" || first == "-h");
    let answered = if asks_for_help {
        // Alone, it is no command of any of these programs, and they say how to call them.
        run(&arguments[..1]).or_else(|usage| Ok(usage.to_string()))
    } else if arguments.iter().any(|argument| argument.is_empty()) {
        Err("an argument is empty: is a variable of your script not set?".into())
    } else {
        run(&arguments)
    };
    let printed = answered.and_then(|answer| match writeln!(io::stdout(), "{answer}") {
        // Whoever reads us, `head` for example, may stop before the end.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        written => Ok(written?),
    });
    match printed {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tell(error);
            ExitCode::FAILURE
        }
    }
}

/// Says a line of the answer, for a program that has several. Whoever reads us may have left: the work goes on, and so does the verdict, that is in the
/// code. A disk that is full is an error.
pub fn say(line: impl Display) -> io::Result<()> {
    match writeln!(io::stdout(), "{line}") {
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}

/// A line of the journal of a service. Nobody may be there to read it, and its disk may be full: the service goes on.
pub fn note(line: impl Display) {
    if let Err(error) = say(line) {
        tell(format_args!("this line could not be written: {error}"));
    }
}

/// Says something beside the answer. In one piece: several of these programs may run in one terminal, or write in one log.
pub fn tell(line: impl Display) {
    io::stderr().write_all(format!("{line}\n").as_bytes()).ok(); // nobody may be there to read it
}
