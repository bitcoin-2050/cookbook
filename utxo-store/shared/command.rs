//! What the programs of this page do around their recipe: they read their words, and say how it ended.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::{self, Write};
use std::process::ExitCode;

/// The words that follow the name of the program.
pub fn words() -> Result<Vec<String>, Box<dyn Error>> {
    let words = words_as_they_are()?;
    refuse_an_empty_one(&words)?;
    Ok(words)
}

/// In a script, `"$FOLDER"` is an empty word when nobody gave it a value. Taken for the name of a folder, it would be the one where we are.
pub fn refuse_an_empty_one(words: &[String]) -> Result<(), &'static str> {
    if words.iter().any(String::is_empty) {
        return Err("a word is empty: does each variable of your script have a value?");
    }
    Ok(())
}

/// For a program that gives some of them to another one.
pub fn words_as_they_are() -> Result<Vec<String>, Box<dyn Error>> {
    let words = std::env::args_os().skip(1).map(|word| {
        let word = word.into_string();
        word.map_err(|word| format!("{}: these letters are not in UTF-8", word.display()).into())
    });
    words.collect()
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

pub fn say(line: impl std::fmt::Display) -> Result<(), Box<dyn Error>> {
    Ok(writeln!(screen(), "{line}")?)
}

/// One line that says what is wrong, and the code 1, so that a script stops too.
pub fn end(outcome: Result<(), Box<dyn Error>>) -> ExitCode {
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        // Whoever read a long list, `head` for example, has enough.
        Err(error) if is_closed_pipe(error.as_ref()) => ExitCode::SUCCESS,
        Err(usage) if is_asked_for_help() => {
            writeln!(io::stdout(), "{usage}").ok(); // whoever reads it may have enough
            ExitCode::SUCCESS
        }
        Err(error) => {
            // In one piece: several programs may write in one log.
            io::stderr().write_all(format!("{error}\n").as_bytes()).ok();
            ExitCode::FAILURE
        }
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
