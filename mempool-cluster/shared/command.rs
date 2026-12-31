//! What is around each program of this page: its arguments, what it prints, its exit code.

use std::error::Error;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::process::ExitCode;

/// Prints what `run` answers. A refusal goes to the standard error, and the exit code is then 1.
pub fn answer(run: impl FnOnce(&[OsString]) -> Result<String, Box<dyn Error>>) -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let asks_for_help = arguments.first().is_some_and(|first| first == "--help" || first == "-h");
    let answered = if asks_for_help {
        // With no word at all, each of these programs says how to call it: `--help` asks for the same.
        run(&[]).or_else(|usage| Ok(usage.to_string()))
    } else if arguments.iter().any(|argument| argument.is_empty()) {
        Err("an argument is empty: is a variable of your script not set?".into())
    } else {
        run(&arguments)
    };
    let printed = answered.and_then(|answer| {
        if answer.is_empty() {
            return Ok(()); // an empty line would be a name for the program that reads us
        }
        match writeln!(io::stdout(), "{answer}") {
            // Whoever reads us, `head` for example, may stop before the end.
            Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
            written => Ok(written?),
        }
    });
    match printed {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // In one piece: several programs may write in one log.
            io::stderr().write_all(format!("{error}\n").as_bytes()).ok();
            ExitCode::FAILURE
        }
    }
}
