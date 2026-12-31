//! What every program of this page does with the words that it is given.

use std::ffi::OsString;
use std::io;

use crate::command::{run_with, write_new};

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

#[test]
fn breaking_a_file_that_is_there_is_not_written_over() {
    let path = std::env::temp_dir().join(format!("a-secret-{}", std::process::id()));
    write_new(&path, "first").unwrap();
    let refusal = write_new(&path, "second").unwrap_err();
    let kept = std::fs::read_to_string(&path);
    std::fs::remove_file(&path).unwrap();
    let words = "there is a file of this name already: take another name";
    assert_eq!(refusal, format!("{}: {words}", path.display()));
    assert_eq!(kept.unwrap(), "first");
}

/// `echo "a secret" > file` opens it to every account of the machine.
#[cfg(unix)]
#[test]
fn breaking_a_secret_that_others_can_read_is_refused() {
    use crate::command::read_secret_text;
    use std::os::unix::fs::PermissionsExt;

    let path = std::env::temp_dir().join(format!("an-open-secret-{}", std::process::id()));
    write_new(&path, "a secret").unwrap();
    let closed = read_secret_text(&path);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let open = read_secret_text(&path);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(closed.unwrap(), "a secret");
    let shown = path.display();
    assert_eq!(open, Err(format!("{shown}: others can read this secret: chmod 600 {shown}")));
}

/// The other errors of a file are said, a pipe or not.
#[test]
fn inverse_another_error_of_a_file_is_said() {
    let refused = |_: &[&str]| Err(io::Error::other("the disk is full").into());
    assert_eq!(run_with(std::iter::empty(), refused).unwrap_err(), "the disk is full");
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
