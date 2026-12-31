//! The tests of `command.rs`, in one recipe of the page.

use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::process::ExitCode;

use crate::command::{Outcome, Output, for_each, if_damaged, is_reader_gone, run_with};

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

/// `head`, once it has enough.
struct Gone;

impl Write for Gone {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// "sequences bitstream not consumed exactly" told nobody that the disk had changed the file.
#[test]
fn breaking_a_damaged_file_is_called_so() {
    let of_the_format = io::Error::new(ErrorKind::InvalidData, "no such block");
    let said = if_damaged(of_the_format).to_string();
    assert_eq!(said, "this file is damaged, or zstd did not make it (no such block)");
    let absent = if_damaged(ErrorKind::NotFound.into()).to_string();
    assert_eq!(absent, io::Error::from(ErrorKind::NotFound).to_string());
}

fn print_to_nobody() -> Outcome {
    let mut output = Output::over(Gone);
    writeln!(output, "a line")?;
    Ok(output.flush()?)
}

#[test]
fn passing_all_are_done_and_the_ones_that_failed_are_counted() {
    let mut done = Vec::new();
    let outcome = for_each([1, 2, 3, 4], |number| {
        done.push(number);
        if number % 2 == 0 { Err("even".into()) } else { Ok(()) }
    });
    assert_eq!(
        (done, outcome.unwrap_err().to_string()),
        (vec![1, 2, 3, 4], "2 of 4 failed".into())
    );
}

#[test]
fn neutral_a_reader_who_has_enough_ends_the_program_without_a_failure() {
    let mut count = 0;
    let outcome = for_each([1, 2, 3], |_| {
        count += 1;
        print_to_nobody()
    });
    assert!(is_reader_gone(&*outcome.unwrap_err()));
    assert_eq!(count, 1);
}

/// `--help` made a folder of this name, or opened a server.
#[test]
fn neutral_a_question_about_the_program_does_nothing() {
    let mut calls = 0;
    for (arguments, expected) in [
        (&["--help"][..], ExitCode::SUCCESS),
        (&["-h", "sample"], ExitCode::SUCCESS),
        (&[""], ExitCode::FAILURE),
        // After the first word, it belongs to somebody else: `dump … pg_dump --help`.
        (&["dump", "--help"], ExitCode::SUCCESS),
    ] {
        let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
        let answer = run_with(&arguments, "usage: a program", |_| {
            calls += 1;
            Ok(())
        });
        assert_eq!(answer, expected, "{arguments:?}");
    }
    assert_eq!(calls, 1);
}

/// It is the same error for the system, and the work was not done.
#[test]
fn breaking_a_connection_that_breaks_is_a_failure() {
    let broken = io::Error::from(ErrorKind::BrokenPipe);
    assert!(!is_reader_gone(&broken));
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first =
        one_piece::first_piece_of(|| crate::command::tell("prices.csv: line 7 has no price"));
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}
