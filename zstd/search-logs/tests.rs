use std::io;

use bitcoin2050_zstd::stream::{encode_all, refusal_of, write::Encoder};
use bitcoin2050_zstd::{CompressionLevel, DecodeError};

use super::*;

#[path = "../shared/command_tests.rs"]
mod command_tests;
#[path = "../shared/test_folder.rs"]
mod test_folder;

use test_folder::{TestFolder, refusal};

const LOG: &str = "GET / 200\nGET /missing 404\nPOST /orders 500\nGET /missing 404\n";

fn packed(text: &[u8]) -> Vec<u8> {
    encode_all(text, CompressionLevel::DEFAULT).unwrap()
}

fn lines_with(log: &[u8], word: &str) -> io::Result<(Vec<String>, EndOfLog)> {
    let mut lines = Vec::new();
    let end = search(log, word.as_bytes(), |number, line| {
        lines.push(format!("{number}: {}", String::from_utf8_lossy(line)));
        Ok(())
    })?;
    Ok((lines, end))
}

#[test]
fn passing_every_line_with_the_word_is_found() {
    let (lines, end) = lines_with(&packed(LOG.as_bytes()), " 404").unwrap();
    assert_eq!(lines, ["2: GET /missing 404", "4: GET /missing 404"]);
    assert_eq!(end, EndOfLog::Whole);
}

#[test]
fn breaking_a_damaged_log_is_not_taken_for_its_end() {
    let mut damaged = packed(&LOG.repeat(1_000).into_bytes());
    let last = damaged.len() - 1; // the checksum
    damaged[last] ^= 1;
    let error = lines_with(&damaged, "404").unwrap_err();
    assert!(matches!(refusal_of(&error), Some(DecodeError::ChecksumMismatch { .. })), "{error}");

    let error = lines_with(LOG.as_bytes(), "404").unwrap_err();
    assert!(matches!(refusal_of(&error), Some(DecodeError::UnknownMagicNumber { .. })), "{error}");
}

/// 3 KB that open into one line of 20 MB.
#[test]
fn breaking_a_line_without_end_does_not_fill_the_memory() {
    let log = [b"GET /\n".to_vec(), vec![b'x'; 20 << 20]].concat();
    let error = lines_with(&packed(&log), "GET").unwrap_err();
    assert_eq!(error.to_string(), "line 2 is too long for a log");
}

#[test]
fn neutral_a_line_that_is_not_text_does_not_stop_the_search() {
    let log = [b"\xFF\xFE\x00 404\n".as_slice(), b"GET / 200\n", b"GET /x 404\n"].concat();
    let (lines, _) = lines_with(&packed(&log), "GET").unwrap();
    assert_eq!(lines, ["2: GET / 200", "3: GET /x 404"]);
}

#[test]
fn inverse_an_empty_word_gives_the_log_back() {
    let (lines, _) = lines_with(&packed(LOG.as_bytes()), "").unwrap();
    let expected: Vec<String> =
        (1..).zip(LOG.lines()).map(|(number, line)| format!("{number}: {line}")).collect();
    assert_eq!(lines, expected);
}

#[test]
fn derived_a_log_still_being_written_gives_what_was_flushed() {
    let mut running = Encoder::new(Vec::new(), CompressionLevel::DEFAULT);
    running.write_all(LOG.as_bytes()).unwrap();
    running.flush().unwrap();
    let (lines, end) = lines_with(running.get_ref(), "500").unwrap();
    assert_eq!(lines, ["3: POST /orders 500"]);
    assert_eq!(end, EndOfLog::Cut);
    assert_eq!(lines_with(b"", "500").unwrap(), (Vec::new(), EndOfLog::Cut));
}

/// `if search-logs … ; then` took the branch of what is found when nothing was. A script that called `grep` before goes on as it was.
#[test]
fn neutral_the_exit_code_is_that_of_grep() {
    let folder = TestFolder::new("search-logs-code");
    let log = folder.write("shop.zst", &packed(LOG.as_bytes()));
    let search_for = |word: &str, log: &Path| search_all(&[word.into(), log.into()]);
    assert_eq!(search_for(" 404", &log).unwrap(), 2);
    assert_eq!(search_for(" 418", &log).unwrap(), 0);
    assert_eq!(refusal(search_for(" 404", &folder.join("absent.zst"))), "1 of 1 failed");

    assert_eq!(exit_code(true, Some(2)), ExitCode::SUCCESS);
    assert_eq!(exit_code(true, Some(0)), ExitCode::from(1));
    assert_eq!(exit_code(false, None), ExitCode::from(2));
    assert_eq!(exit_code(true, None), ExitCode::SUCCESS, "for --help, and for | head");
}
