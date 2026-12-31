//! The lines that wait, in `outbox.rs`.

use std::fs;

use crate::outbox::Outbox;
use crate::stage::Stage;

fn texts(outbox: &Outbox, after: u64) -> Vec<(u64, String)> {
    outbox.waiting_after(after).unwrap().into_iter().map(|one| (one.number, one.text)).collect()
}

#[test]
fn passing_each_line_keeps_its_number() {
    let stage = Stage::new("outbox").unwrap();
    let outbox = Outbox::open(&stage.at("lines")).unwrap();
    for (number, text) in (1..).zip(["one", "two", "three"]) {
        assert_eq!(outbox.add(text), Ok(number));
    }
    outbox.forget_up_to(2).unwrap();
    assert_eq!(outbox.add("four"), Ok(4));
    assert_eq!(texts(&outbox, 0), [(3, "three".to_owned()), (4, "four".to_owned())]);
    assert_eq!(texts(&outbox, 3), [(4, "four".to_owned())]);
}

#[test]
fn breaking_what_was_never_added_cannot_be_forgotten() {
    let stage = Stage::new("outbox").unwrap();
    let outbox = Outbox::open(&stage.at("lines")).unwrap();
    outbox.add("one").unwrap();
    let why = outbox.forget_up_to(2).unwrap_err();
    assert_eq!(why, "the other end has line 2, and the last one here is 1");
    assert_eq!(outbox.add("two\nthree").unwrap_err(), "a line has no end of line in it");
    fs::write(stage.at("lines"), "something else\none\n").unwrap();
    let why = Outbox::open(&stage.at("lines")).err().unwrap();
    assert!(why.ends_with("its first line is damaged"), "{why}");
}

#[test]
fn neutral_forgetting_twice_changes_nothing() {
    let stage = Stage::new("outbox").unwrap();
    let outbox = Outbox::open(&stage.at("lines")).unwrap();
    outbox.add("one").unwrap();
    outbox.add("two").unwrap();
    outbox.forget_up_to(1).unwrap();
    let before = fs::read(stage.at("lines")).unwrap();
    outbox.forget_up_to(1).unwrap();
    outbox.forget_up_to(0).unwrap();
    assert_eq!(fs::read(stage.at("lines")).unwrap(), before);
}

#[test]
fn inverse_the_file_gives_everything_back_and_half_a_line_goes_away() {
    let stage = Stage::new("outbox").unwrap();
    let path = stage.at("lines");
    let outbox = Outbox::open(&path).unwrap();
    for text in ["one", "two", "three"] {
        outbox.add(text).unwrap();
    }
    outbox.forget_up_to(3).unwrap();
    outbox.add("four").unwrap();
    let whole = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("{whole}fi")).unwrap();
    let outbox = Outbox::open(&path).unwrap();
    assert_eq!(texts(&outbox, 0), [(4, "four".to_owned())]);
    assert_eq!(outbox.add("five"), Ok(5));
    assert_eq!(texts(&Outbox::open(&path).unwrap(), 4), [(5, "five".to_owned())]);
}

#[test]
fn derived_an_empty_box_remembers_how_far_it_went() {
    let stage = Stage::new("outbox").unwrap();
    let path = stage.at("lines");
    let outbox = Outbox::open(&path).unwrap();
    outbox.add("one").unwrap();
    outbox.forget_up_to(1).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "after 1\n");
    assert_eq!(Outbox::open(&path).unwrap().last_number(), Ok(1));
}

#[cfg(unix)]
#[test]
fn breaking_a_line_that_the_disk_refuses_takes_no_number() {
    use crate::little_room::{TOO_MUCH_BYTES, has_little_room};
    if !has_little_room("outbox_tests::breaking_a_line_that_the_disk_refuses_takes_no_number") {
        return;
    }
    let stage = Stage::new("outbox").unwrap();
    let outbox = Outbox::open(&stage.at("lines")).unwrap();
    outbox.add("one").unwrap();
    assert!(outbox.add(&"x".repeat(TOO_MUCH_BYTES)).unwrap_err().contains("File too large"));
    assert_eq!(outbox.add("two"), Ok(2));
    let outbox = Outbox::open(&stage.at("lines")).unwrap();
    assert_eq!(texts(&outbox, 0), [(1, "one".to_owned()), (2, "two".to_owned())]);
}

/// One program raises alarms while another one tells them and forgets them.
#[test]
fn derived_what_is_added_while_others_are_forgotten_is_not_lost() {
    const LINES: u64 = 200;
    let stage = Stage::new("outbox").unwrap();
    let path = stage.at("lines");
    let first = Outbox::open(&path).unwrap();
    let second = Outbox::open(&path).unwrap();
    let mut arrived = Vec::new();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for number in 1..=LINES {
                assert_eq!(first.add(&format!("line {number}")), Ok(number));
            }
        });
        while (arrived.len() as u64) < LINES {
            let waiting = second.waiting_after(arrived.len() as u64).unwrap();
            arrived.extend(waiting);
            second.forget_up_to(arrived.len() as u64).unwrap();
        }
    });
    let expected = (1..=LINES).map(|number| (number, format!("line {number}")));
    assert!(arrived.into_iter().map(|one| (one.number, one.text)).eq(expected));
}
