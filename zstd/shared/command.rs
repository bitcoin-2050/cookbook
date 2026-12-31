//! What surrounds each program: its arguments, what it prints, and its errors, in words.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ffi::OsString;
use std::fmt::{self, Display};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::process::ExitCode;

pub type Outcome = Result<(), Box<dyn Error>>;

/// Calls the program with its arguments, or answers `--help` with `usage`.
pub fn run(usage: &str, program: impl FnOnce(&[OsString]) -> Outcome) -> ExitCode {
    run_with(&std::env::args_os().skip(1).collect::<Vec<_>>(), usage, program)
}

pub fn run_with(
    arguments: &[OsString],
    usage: &str,
    program: impl FnOnce(&[OsString]) -> Outcome,
) -> ExitCode {
    // Taken for the name of a folder, it would make one.
    if arguments.first().is_some_and(|first| first == "--help" || first == "-h") {
        say(usage);
        return ExitCode::SUCCESS;
    }
    let empty = arguments.iter().position(|argument| argument.is_empty());
    let outcome = match empty {
        Some(place) => Err(format!("argument {} is empty", place + 1).into()),
        None => program(arguments),
    };
    match outcome {
        Err(error) if !is_reader_gone(&*error) => {
            tell(error);
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}

/// Does the same with each of them. One that fails is told, and does not stop the others. It ends when nobody reads any more.
pub fn for_each<Item>(
    items: impl IntoIterator<Item = Item>,
    mut act: impl FnMut(Item) -> Outcome,
) -> Outcome {
    let (mut count, mut failed) = (0, 0);
    for item in items {
        count += 1;
        if let Err(error) = act(item) {
            if is_reader_gone(&*error) {
                return Err(error);
            }
            failed += 1;
            tell(error);
        }
    }
    if failed > 0 { Err(format!("{failed} of {count} failed").into()) } else { Ok(()) }
}

/// Prints a line. Whoever reads us may have left: the work goes on.
pub fn say(line: impl Display) {
    writeln!(io::stdout(), "{line}").ok();
}

/// In one piece: several programs may write in one log.
pub fn tell(error: impl Display) {
    io::stderr().write_all(format!("{error}\n").as_bytes()).ok();
}

/// The reason why a compressed file does not open is for whoever knows its format. Whoever finds it in the night wants to know that the file is bad.
pub fn if_damaged(error: io::Error) -> io::Error {
    if error.kind() != ErrorKind::InvalidData {
        return error;
    }
    io::Error::new(error.kind(), format!("this file is damaged, or zstd did not make it ({error})"))
}

/// For a program that prints much. Whoever reads it may have enough, as `head` does: it stops there, and has not failed.
pub struct Output<Destination: Write>(BufWriter<Destination>);

/// To write to for as long as the program prints, then to `flush`.
pub fn output() -> Output<io::Stdout> {
    Output::over(io::stdout())
}

impl<Destination: Write> Output<Destination> {
    pub fn over(destination: Destination) -> Self {
        Self(BufWriter::new(destination))
    }
}

impl<Destination: Write> Write for Output<Destination> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes).map_err(told_apart)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush().map_err(told_apart)
    }
}

/// A connection that breaks gives the same error as a reader who leaves, and that one is a failure.
#[derive(Debug)]
struct ReaderGone;

impl Display for ReaderGone {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("nobody reads what is printed any more")
    }
}

impl Error for ReaderGone {}

fn told_apart(error: io::Error) -> io::Error {
    if error.kind() == ErrorKind::BrokenPipe { io::Error::other(ReaderGone) } else { error }
}

pub fn is_reader_gone(error: &(dyn Error + 'static)) -> bool {
    let error = error.downcast_ref::<io::Error>().and_then(io::Error::get_ref);
    matches!(error, Some(error) if error.is::<ReaderGone>())
}
