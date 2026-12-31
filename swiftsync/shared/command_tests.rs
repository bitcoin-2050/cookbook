//! What every program of this page does with the words that it is given.

use std::ffi::OsString;
use std::io;

use crate::command::run_with;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

/// What a program says that gives its words back as its error.
fn heard(typed: &[&str]) -> String {
    let typed = typed.iter().map(OsString::from);
    run_with(typed, |words| Err(words.join("|").into())).unwrap_err()
}

#[test]
fn passing_the_words_come_in_their_order() {
    assert_eq!(heard(&["save", "my photos", "élan"]), "save|my photos|élan");
}

#[test]
fn breaking_an_empty_word_is_told_before_any_work() {
    let words = "a word of this command is empty: a variable may not be set";
    assert_eq!(heard(&["save", "", "list"]), words);
}

#[cfg(unix)]
#[test]
fn breaking_a_word_that_is_no_text_is_shown() {
    use std::os::unix::ffi::OsStringExt;
    use std::process::ExitCode;
    let typed = [OsString::from_vec(b"caf\xe9".to_vec())].into_iter();
    let refusal = run_with(typed, |_| Ok(ExitCode::SUCCESS)).unwrap_err();
    assert_eq!(refusal, "caf\u{fffd}: this word is not in UTF-8");
}

#[test]
fn neutral_whoever_stops_reading_makes_no_error() {
    let closed = |_: &[&str]| Err(io::Error::from(io::ErrorKind::BrokenPipe).into());
    assert!(run_with(std::iter::empty(), closed).is_ok());
}

/// The other errors of a file are said, a pipe or not.
#[test]
fn inverse_another_error_of_a_file_is_said() {
    let refused = |_: &[&str]| Err(io::Error::other("the disk is full").into());
    assert_eq!(run_with(std::iter::empty(), refused).unwrap_err(), "the disk is full");
}

/// The script of the night looks at the code alone: a table that is not there is not a table that differs.
#[test]
fn breaking_a_program_that_could_not_answer_ends_with_2() {
    use std::process::ExitCode;
    let ended = crate::command::run(|_| Err("tills.csv: No such file or directory".into()));
    assert_eq!(ended, ExitCode::from(2));
    assert_eq!(crate::command::run(|_| Ok(ExitCode::FAILURE)), ExitCode::FAILURE);
}

#[test]
fn derived_without_a_word_the_program_decides() {
    assert_eq!(heard(&[]), "");
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first = one_piece::first_piece_of(|| {
        crate::command::run(|_| Err("prices.csv: line 7 has no price".into()))
    });
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}
