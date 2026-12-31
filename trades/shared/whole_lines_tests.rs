//! The lines of `whole_lines.rs`, and what a full disk or a power cut leaves of them.

use std::fs;

use crate::stage::Stage;
use crate::whole_lines::{Wait, WholeLines, on_one_line};

#[test]
fn neutral_letters_that_no_screen_shows_are_written_and_lose_nothing() {
    assert_eq!(on_one_line("door\tforced\u{1b}[2K").unwrap(), "door\\x09forced\\x1B[2K");
    for plain in ["", "doors forced, stop Mill Road", "né à 東京"] {
        assert_eq!(on_one_line(plain).unwrap(), plain);
    }
    assert_eq!(["a\nb", "a\rb"].map(on_one_line), [None, None]);
}

#[test]
fn passing_lines_are_there_when_the_file_opens_again() {
    let stage = Stage::new("whole-lines").unwrap();
    let path = stage.at("lines");
    let (mut lines, before) = WholeLines::open(&path).unwrap();
    assert_eq!(before, "");
    lines.add("one\n", Wait::No).unwrap();
    lines.add("two\nthree\n", Wait::ForTheDisk).unwrap();
    lines.keep().unwrap();
    assert_eq!(WholeLines::open(&path).unwrap().1, "one\ntwo\nthree\n");
}

#[cfg(unix)]
#[test]
fn breaking_a_line_without_room_leaves_nothing_of_itself() {
    use crate::little_room::{TOO_MUCH_BYTES, has_little_room};
    let name = "whole_lines_tests::breaking_a_line_without_room_leaves_nothing_of_itself";
    if !has_little_room(name) {
        return;
    }
    let stage = Stage::new("whole-lines").unwrap();
    let path = stage.at("lines");
    let mut lines = WholeLines::open(&path).unwrap().0;
    lines.add("one\n", Wait::No).unwrap();
    for wait in [Wait::No, Wait::ForTheDisk] {
        let why = lines.add(&("x".repeat(TOO_MUCH_BYTES) + "\n"), wait).unwrap_err();
        assert!(why.contains("lines: File too large"), "{why}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\n");
    }
    // There is room for a shorter one, and it is behind no half.
    lines.add("two\n", Wait::ForTheDisk).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
}

#[cfg(unix)]
#[test]
fn breaking_new_lines_without_room_leave_the_old_ones() {
    use crate::little_room::{TOO_MUCH_BYTES, folder_with_little_room};
    let name = "whole_lines_tests::breaking_new_lines_without_room_leave_the_old_ones";
    let old = "a line of the day\n".repeat(TOO_MUCH_BYTES / 18);
    let folder =
        folder_with_little_room(name, |folder| fs::write(folder.join("lines"), &old).unwrap());
    let Some(folder) = folder else { return };
    let path = folder.join("lines");
    let mut lines = WholeLines::open(&path).unwrap().0;
    let why = lines.begin_again(&format!("page 1\n{old}")).unwrap_err();
    assert!(why.contains("lines: File too large"), "{why}");
    assert!(fs::read_to_string(&path).unwrap() == old);
    // Shorter ones have room, and the next line comes after them.
    lines.begin_again("one\n").unwrap();
    lines.add("two\n", Wait::ForTheDisk).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
}

#[test]
fn neutral_what_another_hand_left_behind_the_last_line_goes_away() {
    let stage = Stage::new("whole-lines").unwrap();
    let path = stage.at("lines");
    let mut lines = WholeLines::open(&path).unwrap().0;
    lines.add("one\n", Wait::No).unwrap();
    fs::write(&path, "one\nhalf of a line that is longer than the next one").unwrap();
    lines.add("two\n", Wait::No).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
}

#[test]
fn inverse_half_a_line_goes_away_with_the_next_one() {
    let stage = Stage::new("whole-lines").unwrap();
    let path = stage.put("lines", "one\ntwo\nthr").unwrap();
    // Whoever opens the file and stops there has taken nothing out of it.
    for _ in 0..2 {
        let (file, lines) = WholeLines::open(&path).unwrap();
        assert_eq!((lines.as_str(), file.half_line()), ("one\ntwo\n", "thr"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\nthr");
    }
    WholeLines::open(&path).unwrap().0.add("four\n", Wait::No).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\nfour\n");
    assert_eq!(WholeLines::open(&path).unwrap().0.half_line(), "");
    fs::write(&path, "no end at all").unwrap();
    assert_eq!(WholeLines::open(&path).unwrap().1, "");
}

#[test]
fn derived_a_file_that_begins_again_has_the_new_lines_alone() {
    let stage = Stage::new("whole-lines").unwrap();
    let path = stage.put("lines", "one\ntwo\nthree\n").unwrap();
    let mut lines = WholeLines::open(&path).unwrap().0;
    lines.begin_again("four\n").unwrap();
    lines.add("five\n", Wait::No).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "four\nfive\n");
}
