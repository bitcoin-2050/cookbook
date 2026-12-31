//! The lines of the day, in `day_book.rs`, whatever cuts them.

use std::fs;
use std::path::Path;

use crate::day_book::{DayBook, is_today_gone};
use crate::signed_pages::{MOST_BODY_BYTES, each_page, page_file};
use crate::workshop::Workshop;

const OWNER: &str = "machine-1";

fn workshop() -> Workshop {
    Workshop::open("day-book").unwrap()
}

fn open(workshop: &Workshop) -> (DayBook, String) {
    DayBook::open(&workshop.stage.at("book"), OWNER).unwrap()
}

/// Adds these lines and closes them, as a program that opens the book for each one.
fn day(workshop: &Workshop, lines: &[&str]) {
    for line in lines {
        open(workshop).0.add(line).unwrap();
    }
    assert!(open(workshop).0.close(&workshop.key).unwrap().is_some());
}

fn pages(workshop: &Workshop) -> Vec<String> {
    let folder = workshop.stage.at("book");
    let mut pages = Vec::new();
    each_page(&folder, OWNER, &workshop.public_key(), |_, page| {
        pages.push(String::from_utf8(page.unwrap().body).unwrap());
    })
    .unwrap();
    pages
}

fn today(workshop: &Workshop) -> impl AsRef<Path> {
    workshop.stage.at("book/today.lines")
}

#[test]
fn passing_two_days_that_say_the_same_are_two_days() {
    let workshop = workshop();
    day(&workshop, &["all is well"]);
    day(&workshop, &["all is well"]);
    assert_eq!(pages(&workshop), ["all is well\n", "all is well\n"]);
}

#[test]
fn passing_a_book_that_stays_open_goes_on_after_a_close() {
    let workshop = workshop();
    let mut book = open(&workshop).0;
    for line in ["one", "two"] {
        book.add(line).unwrap();
        book.keep().unwrap();
        book.close(&workshop.key).unwrap();
    }
    assert_eq!(pages(&workshop), ["one\n", "two\n"]);
}

#[test]
fn breaking_a_line_that_would_be_two() {
    let workshop = workshop();
    for wrong in ["one\ntwo", "one\rtwo", "\n"] {
        let why = open(&workshop).0.add(wrong).unwrap_err();
        assert_eq!(why, "a line has no end of line in it");
    }
}

/// The order that is in the line was not given: nobody must find it in the book later.
#[cfg(unix)]
#[test]
fn breaking_a_line_that_the_disk_refuses_is_nowhere() {
    use crate::little_room::{TOO_MUCH_BYTES, has_little_room};
    if !has_little_room("day_book_tests::breaking_a_line_that_the_disk_refuses_is_nowhere") {
        return;
    }
    let workshop = workshop();
    let mut book = open(&workshop).0;
    book.add_and_keep("one").unwrap();
    assert!(book.add_and_keep(&"x".repeat(TOO_MUCH_BYTES)).unwrap_err().contains("File too large"));
    assert_eq!(
        fs::read_to_string(today(&workshop)).unwrap(),
        "page 1 of machine-1 8fc3b3ad\none\n"
    );
    book.add("two").unwrap();
    book.close(&workshop.key).unwrap();
    assert_eq!(pages(&workshop), ["one\ntwo\n"]);
}

/// The book mends its first line, and there is no room for that: the lines of the day were said to be written, and they still are.
#[cfg(unix)]
#[test]
fn breaking_a_book_that_cannot_be_mended_keeps_its_day() {
    use crate::little_room::{TOO_MUCH_BYTES, folder_with_little_room};
    let name = "day_book_tests::breaking_a_book_that_cannot_be_mended_keeps_its_day";
    let day = "a line of the day\n".repeat(TOO_MUCH_BYTES / 18);
    let folder = folder_with_little_room(name, |folder| {
        fs::write(folder.join("today.lines"), &day).unwrap();
    });
    let Some(folder) = folder else { return };
    let why = DayBook::open(&folder, OWNER).err().unwrap();
    assert!(why.contains("today.lines: File too large"), "{why}");
    assert!(fs::read_to_string(folder.join("today.lines")).unwrap() == day);
}

/// The page is written, and nothing lets its lines leave the file of the day.
#[test]
fn breaking_a_close_that_cannot_begin_the_next_day_puts_no_line_in_two_pages() {
    let workshop = workshop();
    let mut book = open(&workshop).0;
    book.add("one").unwrap();
    // A folder with something in it, where the new file has to be written.
    let in_the_way = workshop.stage.put("book/today.lines.being-written/something", "").unwrap();
    assert!(book.close(&workshop.key).unwrap().is_some());
    assert!(book.add("two").is_err());
    fs::remove_dir_all(in_the_way.parent().unwrap()).unwrap();
    book.add("two").unwrap();
    book.close(&workshop.key).unwrap();
    assert_eq!(pages(&workshop), ["one\n", "two\n"]);
}

/// Lines for two pages and a half, each with its number.
fn long_day() -> Vec<String> {
    let count = 5 * MOST_BODY_BYTES / 2 / 1_000;
    (0..count).map(|number| format!("{number:0999}")).collect()
}

fn add_all(book: &mut DayBook, lines: &[String]) {
    for line in lines {
        book.add(line).unwrap();
    }
}

fn all_lines(workshop: &Workshop) -> Vec<String> {
    pages(workshop).concat().lines().map(str::to_owned).collect()
}

#[test]
fn passing_a_day_that_is_longer_than_a_page_makes_several() {
    let (workshop, lines) = (workshop(), long_day());
    let mut book = open(&workshop).0;
    add_all(&mut book, &lines);
    let seal = book.close(&workshop.key).unwrap();
    book.add("the day after").unwrap();
    book.close(&workshop.key).unwrap();
    let pages = pages(&workshop);
    assert_eq!(pages.len(), 4);
    assert!(pages.iter().all(|page| page.len() <= MOST_BODY_BYTES && page.ends_with('\n')));
    assert!(all_lines(&workshop) == [&lines[..], &["the day after".to_owned()]].concat());
    // The seal that is given is that of the last page of the day.
    let mut seals = Vec::new();
    let see = |_, page: Result<crate::signed_pages::Page, String>| seals.push(page.unwrap().seal);
    each_page(&workshop.stage.at("book"), OWNER, &workshop.public_key(), see).unwrap();
    assert_eq!(seal, Some(seals[2]));
}

/// The power goes when the first page of a long day is there, and the file of the day still has all the lines.
#[test]
fn inverse_a_cut_between_two_pages_of_a_day_loses_no_line_and_repeats_none() {
    let (workshop, lines) = (workshop(), long_day());
    add_all(&mut open(&workshop).0, &lines);
    let before = fs::read(today(&workshop)).unwrap();
    open(&workshop).0.close(&workshop.key).unwrap();
    for page in [2, 3] {
        fs::remove_file(page_file(&workshop.stage.at("book"), page)).unwrap();
    }
    fs::write(today(&workshop), before).unwrap();
    let waiting = crate::day_book::lines_of_today(&workshop.stage.at("book")).unwrap();
    let (mut book, after) = open(&workshop);
    assert!(waiting == after, "whoever only reads sees the same lines");
    assert_eq!(all_lines(&workshop).len() + after.lines().count(), lines.len());
    book.close(&workshop.key).unwrap();
    assert!(all_lines(&workshop) == lines);
}

/// The same, when it is the disk that lets nothing be written between the two pages.
#[test]
fn breaking_a_long_day_that_cannot_be_closed_at_once_keeps_its_other_lines() {
    let (workshop, lines) = (workshop(), long_day());
    let mut book = open(&workshop).0;
    add_all(&mut book, &lines);
    let in_the_way = workshop.stage.put("book/today.lines.being-written/something", "").unwrap();
    assert!(book.close(&workshop.key).is_err());
    assert!(book.add("the day after").is_err());
    assert_eq!(pages(&workshop).len(), 1);
    fs::remove_dir_all(in_the_way.parent().unwrap()).unwrap();
    book.add("the day after").unwrap();
    book.close(&workshop.key).unwrap();
    assert!(all_lines(&workshop) == [&lines[..], &["the day after".to_owned()]].concat());
}

#[test]
fn breaking_a_line_that_is_longer_than_a_page() {
    let workshop = workshop();
    let why = open(&workshop).0.add(&"x".repeat(MOST_BODY_BYTES)).unwrap_err();
    assert_eq!(why, format!("a line of {MOST_BODY_BYTES} bytes is longer than a page"));
    open(&workshop).0.add(&"x".repeat(MOST_BODY_BYTES - 1)).unwrap();
    assert!(open(&workshop).0.close(&workshop.key).unwrap().is_some());
}

#[test]
fn neutral_an_empty_day_makes_no_page() {
    let workshop = workshop();
    day(&workshop, &["one"]);
    assert_eq!(open(&workshop).0.close(&workshop.key), Ok(None));
    assert_eq!(pages(&workshop).len(), 1);
}

#[test]
fn inverse_a_close_that_was_cut_puts_no_line_in_two_pages() {
    let workshop = workshop();
    open(&workshop).0.add("one").unwrap();
    let before = fs::read(today(&workshop)).unwrap();
    day(&workshop, &["two"]);
    // The page was written, and its lines were not taken out yet.
    fs::write(today(&workshop), before).unwrap();
    let (book, lines) = open(&workshop);
    assert_eq!(lines, "");
    drop(book);
    day(&workshop, &["three"]);
    assert_eq!(pages(&workshop), ["one\ntwo\n", "three\n"]);
}

#[test]
fn inverse_half_a_line_goes_away_and_the_others_stay() {
    let workshop = workshop();
    open(&workshop).0.add("one").unwrap();
    let whole = fs::read_to_string(today(&workshop)).unwrap();
    fs::write(today(&workshop), format!("{whole}tw")).unwrap();
    assert_eq!(open(&workshop).1, "one\n");
    day(&workshop, &["three"]);
    assert_eq!(pages(&workshop), ["one\nthree\n"]);
}

#[test]
fn derived_a_damaged_first_line_loses_no_other_one() {
    let workshop = workshop();
    day(&workshop, &["one"]);
    open(&workshop).0.add("two").unwrap();
    let text = fs::read_to_string(today(&workshop)).unwrap();
    let first = "page 2 of machine-1 4e47fbef\n";
    assert_eq!(text, format!("{first}two\n"));
    fs::write(today(&workshop), text.replace(first, "")).unwrap();
    assert_eq!(open(&workshop).1, "two\n");
    day(&workshop, &["three"]);
    assert_eq!(pages(&workshop), ["one\n", "two\nthree\n"]);
    // A file that a power cut left empty begins again.
    fs::write(today(&workshop), "").unwrap();
    assert_eq!(open(&workshop).1, "");
    let first = fs::read_to_string(today(&workshop)).unwrap();
    assert!(first.starts_with("page 3 of machine-1 ") && first.ends_with('\n'), "{first}");
}

/// Somebody took the key of another bench: their name was on the first page, and nobody believed it any more.
#[test]
fn breaking_the_book_of_somebody_else_is_refused_from_its_first_day() {
    let workshop = workshop();
    open(&workshop).0.add("one").unwrap();
    let folder = workshop.stage.at("book");
    for _ in 0..2 {
        let before = fs::read(today(&workshop)).unwrap();
        let refusal = DayBook::open(&folder, "machine-2").err();
        let why = format!("{}: it is of {OWNER}, not of machine-2", folder.display());
        assert_eq!(refusal, Some(why));
        assert_eq!(fs::read(today(&workshop)).unwrap(), before);
        day(&workshop, &["two"]);
    }
}

/// The same name, and the key of somebody else: the day is not closed, and none of its lines is lost.
#[test]
fn breaking_a_day_that_another_key_closes_stays_open() {
    let workshop = workshop();
    day(&workshop, &["one"]);
    let mut book = open(&workshop).0;
    book.add("two").unwrap();
    let stranger = Workshop::open("day-book-stranger").unwrap();
    let why = book.close(&stranger.key).unwrap_err();
    assert!(
        why.ends_with("this is not the key that signs here: signer.public says which one does"),
        "{why}"
    );
    book.add("three").unwrap();
    book.close(&workshop.key).unwrap();
    assert_eq!(pages(&workshop), ["one\n", "two\nthree\n"]);
}

/// One bit of the name, or of its check: it is not taken for the name of somebody else, and the recorder goes on.
#[test]
fn neutral_a_name_that_the_disk_has_damaged_stops_nobody() {
    let workshop = workshop();
    open(&workshop).0.add("one").unwrap();
    let whole = fs::read(today(&workshop)).unwrap();
    for place in 0..whole.len() - "\none\n".len() {
        let mut damaged = whole.clone();
        damaged[place] ^= 1;
        fs::write(today(&workshop), damaged).unwrap();
        assert_eq!(open(&workshop).1, "one\n", "{place}");
        assert_eq!(fs::read(today(&workshop)).unwrap(), whole, "{place}");
    }
}

/// Half a line is in no page, and it is still there for the next one who opens the book: they may know what it was.
#[test]
fn neutral_half_a_line_is_in_no_page_and_stays_until_the_next_one() {
    let workshop = workshop();
    open(&workshop).0.add("one").unwrap();
    let whole = fs::read_to_string(today(&workshop)).unwrap();
    fs::write(today(&workshop), format!("{whole}tw")).unwrap();
    for _ in 0..2 {
        let (book, lines) = open(&workshop);
        assert_eq!((lines.as_str(), book.half_line()), ("one\n", "tw"));
    }
    // The first line is damaged too, and is written again.
    fs::write(today(&workshop), format!("{whole}tw").replacen("page", "pagf", 1)).unwrap();
    assert_eq!(open(&workshop).0.half_line(), "tw");
    assert_eq!(fs::read_to_string(today(&workshop)).unwrap(), format!("{whole}tw"));
    open(&workshop).0.close(&workshop.key).unwrap();
    assert_eq!(pages(&workshop), ["one\n"]);
}

/// A new book has its file from the first instant: without it, or with nothing in it, the lines of the first day are lost.
#[test]
fn breaking_the_file_of_the_first_day_is_missed_when_it_is_gone_or_empty() {
    let workshop = workshop();
    let folder = workshop.stage.at("book");
    assert_eq!(is_today_gone(&folder), Ok(false), "there is no book yet");
    drop(open(&workshop));
    assert_eq!(is_today_gone(&folder), Ok(false));
    fs::write(today(&workshop), "").unwrap();
    assert_eq!(is_today_gone(&folder), Ok(true));
    fs::remove_file(today(&workshop)).unwrap();
    assert_eq!(is_today_gone(&folder), Ok(true));
}

#[test]
fn neutral_a_book_of_before_has_no_name_and_gets_one() {
    let workshop = workshop();
    day(&workshop, &["one"]);
    fs::write(today(&workshop), "page 2\ntwo\n").unwrap();
    assert_eq!(open(&workshop).1, "two\n");
    let text = fs::read_to_string(today(&workshop)).unwrap();
    assert_eq!(text, "page 2 of machine-1 4e47fbef\ntwo\n");
}

#[test]
fn derived_a_page_that_is_gone_is_told_until_the_next_closing() {
    let workshop = workshop();
    day(&workshop, &["one"]);
    assert!(!open(&workshop).0.has_lost_pages());
    fs::remove_file(page_file(&workshop.stage.at("book"), 1)).unwrap();
    for _ in 0..2 {
        let mut book = open(&workshop).0;
        assert!(book.has_lost_pages());
        book.add("two").unwrap(); // whoever records an emergency still writes it
    }
    day(&workshop, &["three"]);
    assert!(!open(&workshop).0.has_lost_pages());
    assert_eq!(pages(&workshop), ["two\ntwo\nthree\n"]);
}
