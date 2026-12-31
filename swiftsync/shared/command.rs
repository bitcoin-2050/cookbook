//! What each program of this page does around its work: it reads the words of the command, and says in a sentence what went wrong.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

/// What the program ends with when it could not do its work. 1 is an answer, as for `diff` and `grep`: the tables differ, a product is wrong. A script
/// that runs at night must not take one for the other.
const NO_ANSWER: u8 = 2;

/// Gives `work` the words typed after the name of the program. An error is said on the error output, and the program ends with 2.
pub fn run(work: impl FnOnce(&[&str]) -> Result<ExitCode, Box<dyn Error>>) -> ExitCode {
    run_with(std::env::args_os().skip(1), work).unwrap_or_else(|error| {
        // In one piece: several programs may write in one log.
        let _ = io::stderr().write_all(format!("{error}\n").as_bytes()); // nobody may be there to read it
        ExitCode::from(NO_ANSWER)
    })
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

/// The same with these words. The error is the sentence to say.
pub fn run_with(
    typed: impl Iterator<Item = OsString>,
    work: impl FnOnce(&[&str]) -> Result<ExitCode, Box<dyn Error>>,
) -> Result<ExitCode, String> {
    let mut words = Vec::new();
    for word in typed {
        let word = word.into_string();
        let word = word.map_err(|word| format!("{}: this word is not in UTF-8", word.display()))?;
        if word.is_empty() {
            return Err("a word of this command is empty: a variable may not be set".to_owned());
        }
        words.push(word);
    }
    if matches!(words.first().map(String::as_str), Some("--help" | "-h")) {
        // With no word at all, each of these programs says how to call it: `--help` asks for the same.
        return work(&[]).or_else(|usage| {
            writeln!(io::stdout(), "{usage}").ok(); // whoever asked may have left
            Ok(ExitCode::SUCCESS)
        });
    }
    match work(&words.iter().map(String::as_str).collect::<Vec<_>>()) {
        // Whoever read a long list, `head` for example, has enough.
        Err(error) if is_closed_pipe(&*error) => Ok(ExitCode::SUCCESS),
        outcome => outcome.map_err(|error| error.to_string()),
    }
}

fn is_closed_pipe(error: &(dyn Error + 'static)) -> bool {
    let error = error.downcast_ref::<io::Error>();
    error.is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
}
