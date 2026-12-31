use std::fs;

use demonstration::{DAYS, MONDAY, TRAIN, play, recorder, week};
use signed_pages::{MOST_BODY_BYTES, page_file};
use workshop::Workshop;

use super::*;

const LATE: u64 = 3_600;

fn refusal(result: Result<(), String>) -> String {
    result.unwrap_err()
}

#[test]
fn passing_a_week_is_read_by_somebody_else() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let seals = week(&depot, "train", TRAIN).unwrap();
    let folder = depot.stage.at("train");
    let finding = inquire(&folder, TRAIN, &depot.public_key(), seals.last()).unwrap();
    let whole = Finding { good_pages: DAYS, events: 19, emergencies: 2, faults: Vec::new() };
    assert_eq!(finding, whole);
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = stage::Stage::new("train-recorder-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    let (folder, public, secret) = (place("log"), place("tram-9.public"), place("tram-9.secret"));
    say(&["new-keys", &place("tram-9")]).unwrap();
    say(&["note", &folder, "tram-9", "ordinary", "in service"]).unwrap();
    say(&["note", &folder, "tram-9", "emergency", "doors forced, stop Mill Road"]).unwrap();
    let seal = say(&["close", &folder, &secret]).unwrap();
    let good = "1 good page read, 2 events, 1 of them urgent";
    assert_eq!(say(&["inquire", &folder, &public, &seal]).unwrap(), good);
    let now = clock::written(now_seconds().unwrap());
    let near = say(&["around", &folder, &public, &now, "5"]).unwrap();
    assert!(near.ends_with("EMERGENCY doors forced, stop Mill Road"), "{near}");
    let old = "aa".repeat(32);
    assert!(
        say(&["inquire", &folder, &public, &old])
            .unwrap_err()
            .contains("the seal that you kept is not here")
    );
    assert_eq!(
        say(&["close", &folder, &secret]).unwrap_err(),
        format!("nothing happened since page 1, whose seal is {seal}")
    );
    assert_eq!(say(&["note", &folder, "tram-9", "urgent", "x"]).unwrap_err(), USAGE);
}

#[test]
fn breaking_an_end_that_was_cut() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let seals = week(&depot, "train", TRAIN).unwrap();
    let shorter = depot.copy_pages("train", "shorter", 1..=2).unwrap();
    let public = depot.public_key();
    let faults = |kept| inquire(&shorter, TRAIN, &public, kept).unwrap().faults;
    assert_eq!(
        faults(seals.last()),
        ["the page of the seal that you kept is not here: the end was cut, or this is an old copy"]
    );
    // Without a seal from elsewhere, nothing can tell.
    assert!(faults(None).is_empty());
}

#[test]
fn breaking_an_event_that_cannot_be_written() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let mut on_board = recorder(&depot, "train", TRAIN).unwrap();
    let monday = clock::seconds_of(MONDAY).unwrap();
    on_board.note(monday, Kind::Ordinary, "in service").unwrap();
    // A second line would be an event that nobody noted.
    let two = "all is well\n2027-03-01 05:41:00 EMERGENCY fire";
    let why = "an event is one line of 1000 bytes at most";
    assert_eq!(refusal(on_board.note(monday, Kind::Ordinary, two)), why);
    assert_eq!(refusal(on_board.note(monday, Kind::Ordinary, &"a".repeat(1_001))), why);
    // Twelve letters and a tab, as a machine sends them: the emergency was refused, and for its length.
    on_board.note(monday, Kind::Emergency, "door\tforced").unwrap();
    let today = fs::read_to_string(depot.stage.at("train/today.lines")).unwrap();
    assert!(today.ends_with(" EMERGENCY door\\x09forced\n"), "{today}");
    // Nobody closed Monday, and an emergency of Tuesday is on the disk all the same.
    let tuesday = monday + clock::SECONDS_IN_A_DAY;
    on_board.note(tuesday, Kind::Emergency, "fire").unwrap();
    let today = fs::read_to_string(depot.stage.at("train/today.lines")).unwrap();
    assert!(today.ends_with("\n2027-03-02 05:40:00 EMERGENCY fire\n"), "{today}");
}

/// The evening is closed at ten, and something happens at five past: the whole next day was refused.
#[test]
fn passing_an_event_after_the_closing_and_the_day_that_follows() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let mut on_board = recorder(&depot, "train", TRAIN).unwrap();
    let at = |time: &str| clock::seconds_of(time).unwrap();
    on_board.note(at("2027-03-02 05:40"), Kind::Ordinary, "in service").unwrap();
    on_board.close_day(&depot.key).unwrap();
    on_board.note(at("2027-03-02 22:05"), Kind::Ordinary, "doors closed at the depot").unwrap();
    on_board.note(at("2027-03-03 05:50"), Kind::Ordinary, "in service").unwrap();
    on_board.note(at("2027-03-03 14:32"), Kind::Emergency, "signal 214 at danger").unwrap();
    let seal = on_board.close_day(&depot.key).unwrap();
    let folder = depot.stage.at("train");
    let finding = inquire(&folder, TRAIN, &depot.public_key(), seal.as_ref()).unwrap();
    let whole = Finding { good_pages: 2, events: 4, emergencies: 1, faults: Vec::new() };
    assert_eq!(finding, whole);
    let near = around(&folder, TRAIN, &depot.public_key(), "2027-03-03 14:32", 1).unwrap();
    assert_eq!(near.0, ["2027-03-03 14:32:00 EMERGENCY signal 214 at danger"]);
}

#[test]
fn passing_three_days_without_a_closing_are_written_and_somebody_is_told() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let monday = clock::seconds_of(MONDAY).unwrap();
    for day in 0..3 {
        let now = monday + day * clock::SECONDS_IN_A_DAY;
        // Opened again each morning: what waits is known from the disk.
        let mut on_board = recorder(&depot, "train", TRAIN).unwrap();
        on_board.note(now, Kind::Emergency, "doors forced").unwrap();
        let evening = on_board.late_close(now + 16 * LATE);
        let is_late = evening.is_some_and(|told| {
            told.starts_with("no page was closed since 2027-03-01 05:40, and nothing signs these ")
        });
        assert_eq!(is_late, day > 0, "day {day}");
    }
    let mut on_board = recorder(&depot, "train", TRAIN).unwrap();
    let seal = on_board.close_day(&depot.key).unwrap();
    assert_eq!(on_board.late_close(monday + 9 * clock::SECONDS_IN_A_DAY), None);
    let folder = depot.stage.at("train");
    let finding = inquire(&folder, TRAIN, &depot.public_key(), seal.as_ref()).unwrap();
    assert_eq!((finding.good_pages, finding.emergencies), (1, 3));
}

/// More events than a page takes: nothing is refused, somebody is told from half a page on, and the closing makes two pages.
#[test]
fn breaking_a_page_that_is_full_refuses_no_emergency() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let mut on_board = recorder(&depot, "train", TRAIN).unwrap();
    let monday = clock::seconds_of(MONDAY).unwrap();
    let text = "x".repeat(1_000);
    let (mut ordinary, mut told_at) = (0, None);
    while on_board.waiting_bytes() + 1_100 < MOST_BODY_BYTES as u64 {
        on_board.note(monday, Kind::Ordinary, &text).unwrap();
        ordinary += 1;
        if on_board.late_close(monday).is_some() {
            told_at.get_or_insert(on_board.waiting_bytes());
        }
    }
    let half = MOST_BODY_BYTES as u64 / 2;
    assert!(told_at.is_some_and(|bytes| (half..half + 2_000).contains(&bytes)), "{told_at:?}");
    for number in 0..3 {
        on_board.note(monday, Kind::Emergency, &format!("fire {number} {text:.900}")).unwrap();
    }
    let seal = on_board.close_day(&depot.key).unwrap();
    let folder = depot.stage.at("train");
    let finding = inquire(&folder, TRAIN, &depot.public_key(), seal.as_ref()).unwrap();
    let whole = Finding { good_pages: 2, events: ordinary + 3, emergencies: 3, faults: Vec::new() };
    assert_eq!(finding, whole);
}

#[test]
fn neutral_a_damaged_day_leaves_the_others_as_they_were() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let seals = week(&depot, "train", TRAIN).unwrap();
    let folder = depot.stage.at("train");
    fs::write(page_file(&folder, 2), "nothing of a page").unwrap();
    let finding = inquire(&folder, TRAIN, &depot.public_key(), seals.last()).unwrap();
    assert_eq!((finding.good_pages, finding.events, finding.emergencies), (4, 16, 2));
    assert_eq!(finding.faults, ["page 2: it was cut"]);
    // What is near is given, and the page that may have more of it is told.
    let near = around(&folder, TRAIN, &depot.public_key(), "2027-03-03 14:32", 1).unwrap();
    assert_eq!((near.0.len(), near.1), (4, vec!["page 2: it was cut".to_owned()]));
}

#[test]
fn inverse_after_a_power_cut_the_day_goes_on() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let monday = clock::seconds_of(MONDAY).unwrap();
    let note = |after: u64, text: &str| {
        recorder(&depot, "train", TRAIN)
            .unwrap()
            .note(monday + after, Kind::Emergency, text)
            .unwrap();
    };
    note(0, "smoke in car 2");
    let today = depot.stage.at("train/today.lines");
    let whole = fs::read_to_string(&today).unwrap();
    fs::write(&today, format!("{whole}2027-03-01 05:4")).unwrap();
    note(LATE, "smoke cleared");
    let expected = "page 1 of train-407 cef278f1\n2027-03-01 05:40:00 EMERGENCY smoke in car 2\n2027-03-01 06:40:00 EMERGENCY smoke cleared\n";
    assert_eq!(fs::read_to_string(&today).unwrap(), expected);
}

#[test]
fn inverse_a_day_closed_during_a_power_cut_is_counted_once() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    let monday = clock::seconds_of(MONDAY).unwrap();
    let mut on_board = recorder(&depot, "train", TRAIN).unwrap();
    on_board.note(monday, Kind::Ordinary, "in service").unwrap();
    let today = depot.stage.at("train/today.lines");
    let events = fs::read(&today).unwrap();
    on_board.close_day(&depot.key).unwrap();
    drop(on_board);
    // The page is there, and the power went before the events were taken out.
    fs::write(&today, events).unwrap();
    assert_eq!(recorder(&depot, "train", TRAIN).unwrap().close_day(&depot.key), Ok(None));
    let folder = depot.stage.at("train");
    assert_eq!(inquire(&folder, TRAIN, &depot.public_key(), None).unwrap().events, 1);
}

#[test]
fn derived_an_event_of_another_day_is_not_near() {
    let depot = Workshop::open("train-recorder-test").unwrap();
    week(&depot, "train", TRAIN).unwrap();
    let folder = depot.stage.at("train");
    let public = depot.public_key();
    let near = |moment, minutes| {
        around(&folder, TRAIN, &public, moment, minutes).map(|(events, _)| events)
    };
    assert_eq!(
        near("2027-03-03 05:40", 0).unwrap(),
        ["2027-03-03 05:40:00 ordinary cab 1 in service, driver 5521"]
    );
    assert!(near("2027-03-03 03:00", 10).unwrap().is_empty());
    assert_eq!(near("2027-03-03 14:32", 1_440).unwrap_err(), "a day of minutes at most");
    assert!(near("yesterday", 1).unwrap_err().starts_with("\"yesterday\": a time is written"));
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
