//! A bench, two shifts and their parts, then what somebody at the plant could try on the register.

use std::path::PathBuf;

use super::clock::seconds_of;
use super::day_book::DayBook;
use super::signed_pages::page_file;
use super::workshop::Workshop;
use super::*;

const BENCH: &str = "own"; // the name of the keys of a workshop
const LIMITS: &str = include_str!("sample/limits.csv");
const GOOD: [&str; 3] = ["pressure_bar=201", "leak_ml_min=1.4", "current_a=1.31"];
const LEAKING: [&str; 3] = ["pressure_bar=198", "leak_ml_min=3.1", "current_a=1.30"];

struct Plant {
    workshop: Workshop,
    now: u64,
}

impl Plant {
    fn new() -> Self {
        let workshop = Workshop::open("test-bench").unwrap();
        Self { workshop, now: seconds_of("2027-03-02 06:00").unwrap() }
    }

    fn register(&self) -> PathBuf {
        self.workshop.stage.at("register")
    }

    /// As the program does it: the register is opened again for each line.
    fn bench(&mut self) -> (Bench, u64) {
        self.now += 40;
        (Bench::open(&self.register(), BENCH).unwrap(), self.now)
    }

    fn limits(&mut self, table: &str) {
        let (mut bench, now) = self.bench();
        bench.set_limits(now, Limits::read_table(table).unwrap()).unwrap();
    }

    fn record(&mut self, part: &str, measures: [&str; 3]) -> Result<Vec<String>, String> {
        let (mut bench, now) = self.bench();
        bench.record(now, part, &Measures::read(measures).unwrap())
    }

    fn close(&mut self) -> [u8; 32] {
        let (mut bench, _) = self.bench();
        bench.close_shift(&self.workshop.key).unwrap().unwrap()
    }

    fn read(&self, kept: Option<&[u8; 32]>) -> Finding {
        Finding::read(&self.register(), BENCH, &self.workshop.public_key(), kept).unwrap()
    }
}

/// Two shifts: B-2 leaks, and is good at its third try, in the second shift. B-3 leaks and never comes back.
fn two_shifts() -> (Plant, [u8; 32]) {
    let mut plant = Plant::new();
    plant.limits(LIMITS);
    plant.record("B-1", GOOD).unwrap();
    for part in ["B-2", "B-2", "B-3"] {
        plant.record(part, LEAKING).unwrap();
    }
    plant.close();
    plant.limits(LIMITS);
    plant.record("B-2", GOOD).unwrap();
    let seal = plant.close();
    (plant, seal)
}

#[test]
fn passing_every_try_of_a_part_is_there_with_its_limits() {
    let (plant, seal) = two_shifts();
    let finding = plant.read(Some(&seal));
    assert_eq!(finding.faults, [""; 0]);
    let limits = "current_a=1.1..1.6 leak_ml_min=0..2.0 pressure_bar=180..220";
    assert_eq!(
        story_of(&finding, "B-2"),
        [
            "2027-03-02 06:02:00, page 1: current_a=1.30 leak_ml_min=3.1 pressure_bar=198: BAD, leak_ml_min 3.1 is not in 0..2.0".to_owned(),
            "2027-03-02 06:02:40, page 1: current_a=1.30 leak_ml_min=3.1 pressure_bar=198: BAD, leak_ml_min 3.1 is not in 0..2.0".to_owned(),
            format!("2027-03-02 06:05:20, page 2: current_a=1.31 leak_ml_min=1.4 pressure_bar=201: good, for {limits}"),
            "B-2: good, on the bench 3 times".to_owned(),
        ]
    );
    assert_eq!(story_of(&finding, "B-9"), ["B-9 was never on this bench"]);
}

#[test]
fn passing_the_parts_that_were_tried_again_are_named() {
    let (plant, _) = two_shifts();
    assert_eq!(
        told(&plant.read(None)),
        [
            "2 good pages read, 3 parts: 1 good at once, 1 after several tries, 1 bad",
            "B-2 was good at its try number 3",
            "B-3 is BAD",
            "2027-03-02 06:00:40, the limits became current_a=1.1..1.6 leak_ml_min=0..2.0 pressure_bar=180..220",
        ]
    );
}

/// On a bad Friday, somebody makes the limits wider, and puts them back in the evening.
#[test]
fn breaking_limits_that_were_wider_for_an_hour_are_told() {
    let mut plant = Plant::new();
    plant.limits(LIMITS);
    assert!(!plant.record("B-1", LEAKING).unwrap().is_empty());
    plant.limits(&LIMITS.replace("2.0", "3.5"));
    assert!(plant.record("B-1", LEAKING).unwrap().is_empty());
    plant.limits(LIMITS);
    plant.close();
    let finding = plant.read(None);
    let leaks: Vec<String> = finding.changes.iter().map(|(_, limits)| limits.to_string()).collect();
    assert_eq!(leaks.len(), 3);
    assert!(leaks[1].contains("leak_ml_min=0..3.5"), "{leaks:?}");
    let story = story_of(&finding, "B-1");
    assert!(
        story[1]
            .ends_with(": good, for current_a=1.1..1.6 leak_ml_min=0..3.5 pressure_bar=180..220")
    );
}

#[test]
fn breaking_a_measure_that_a_station_forgets_or_invents_is_refused() {
    let mut plant = Plant::new();
    plant.limits(LIMITS);
    let (mut bench, now) = plant.bench();
    let mut refusal = |words: &[&str]| {
        let measures = Measures::read(words.iter().copied()).unwrap();
        bench.record(now, "B-1", &measures).unwrap_err()
    };
    assert_eq!(refusal(&GOOD[..2]), "current_a is missing");
    assert_eq!(refusal(&[]), "current_a is missing");
    let one_more = [&GOOD[..], &["noise_db=41"]].concat();
    assert_eq!(refusal(&one_more), "noise_db: there is no limit for this measure");
    drop(bench);
    let (_, lines) = DayBook::open(&plant.register(), BENCH).unwrap();
    assert_eq!(lines.lines().count(), 1, "only the limits: {lines}");
}

#[test]
fn breaking_a_shift_without_limits_tries_no_part() {
    let mut plant = Plant::new();
    let refusal = "no limits in this shift yet: say them first";
    assert_eq!(plant.record("B-1", GOOD).unwrap_err(), refusal);
    plant.limits(LIMITS);
    plant.record("B-1", GOOD).unwrap();
    plant.close();
    assert_eq!(plant.record("B-1", GOOD).unwrap_err(), refusal);
}

/// The program of a bench keeps the register open all day, and says what the command says.
#[test]
fn breaking_a_bench_that_stays_open_has_the_same_rules() {
    let mut plant = Plant::new();
    let (mut bench, now) = plant.bench();
    let (narrow, wide) = (LIMITS.to_owned(), LIMITS.replace("2.0", "3.5"));
    let leaking = Measures::read(LEAKING).unwrap();
    let mut leaks = Vec::new();
    for table in [&narrow, &wide] {
        bench.set_limits(now, Limits::read_table(table).unwrap()).unwrap();
        leaks.push(!bench.record(now, "B-1", &leaking).unwrap().is_empty());
    }
    assert_eq!(leaks, [true, false]);
    bench.close_shift(&plant.workshop.key).unwrap().unwrap();
    let refusal = bench.record(now, "B-1", &leaking).unwrap_err();
    assert_eq!(refusal, "no limits in this shift yet: say them first");
    assert_eq!(plant.read(None).tries.len(), 2);
}

/// The disk is full in the middle of a line. The station is told, so the try must be nowhere, and the next one must be whole.
#[cfg(unix)]
#[test]
fn breaking_a_try_that_the_disk_refuses_is_not_in_the_register() {
    use crate::little_room::{TOO_MUCH_BYTES, has_little_room};
    if !has_little_room("tests::breaking_a_try_that_the_disk_refuses_is_not_in_the_register") {
        return;
    }
    let mut plant = Plant::new();
    plant.limits(LIMITS);
    let (mut bench, now) = plant.bench();
    let long = format!("leak_ml_min=1.{}", "0".repeat(TOO_MUCH_BYTES));
    let long = Measures::read([GOOD[0], &long, GOOD[2]]).unwrap();
    let refusal = bench.record(now, "B-1", &long).unwrap_err();
    assert!(refusal.contains("File too large"), "{refusal}");
    assert_eq!(bench.record(now, "B-2", &Measures::read(GOOD).unwrap()), Ok(vec![]));
    bench.close_shift(&plant.workshop.key).unwrap().unwrap();
    let finding = plant.read(None);
    assert_eq!(finding.faults, [""; 0]);
    let parts: Vec<&str> = finding.tries.iter().map(|one| one.part.as_str()).collect();
    assert_eq!(parts, ["B-2"]);
}

/// With a line end or a space in it, the number of a part would write another line of the register.
#[test]
fn breaking_a_name_or_a_number_that_is_not_one_is_refused() {
    let mut plant = Plant::new();
    plant.limits(LIMITS);
    for part in ["", "B 1", "B-1\n2027-03-02 07:00:00 test B-2", "B=1", "B,1", &"B".repeat(101)] {
        let expected = format!("{part:?}: a name is one word, without `=` or a comma");
        assert_eq!(plant.record(part, GOOD).unwrap_err(), expected);
    }
    for (word, why) in [
        ("leak_ml_min", "`leak_ml_min`: a measure is written leak_ml_min=1.4, without a space"),
        ("leak_ml_min=nan", "`nan`: a number is written 1.4"),
        ("leak_ml_min=1,4", "`1,4`: a number is written 1.4"),
        ("leak_ml_min=1e-9", "`1e-9`: a number is written 1.4"),
        ("leak_ml_min=", "``: a number is written 1.4"),
    ] {
        assert_eq!(Measures::read([word]).unwrap_err(), why);
    }
    assert_eq!(Measures::read(["a=1", "a=2"]).unwrap_err(), "a is there twice");
}

#[test]
fn breaking_a_table_of_limits_that_nothing_can_meet_is_refused() {
    let refusal = |table: &str| Limits::read_table(table).unwrap_err();
    assert_eq!(refusal("leak,0,2\n"), "line 1: `measure,low,high` is expected");
    assert_eq!(refusal("measure,low,high\n"), "line 2: there is no measure");
    let lines = |lines: &str| refusal(&format!("measure,low,high\n{lines}"));
    assert_eq!(lines("leak,2,0\n"), "line 2: no part is between 2 and 0");
    assert_eq!(lines("leak,0\n"), "line 2: `measure,low,high` is expected");
    assert_eq!(lines("leak,0,2\nleak,0,3\n"), "line 3: leak is there twice");
    assert_eq!(lines("leak,0,inf\n"), "line 2: `inf`: a number is written 1.4");
}

/// The page is named, and what the others say is still told.
#[test]
fn breaking_a_measure_changed_in_a_page_is_seen() {
    let (plant, seal) = two_shifts();
    let page = page_file(&plant.register(), 1);
    let bytes = fs::read(&page).unwrap();
    let place = bytes.windows(3).position(|letters| letters == b"3.1").unwrap();
    let mut changed = bytes.clone();
    changed[place] = b'1';
    fs::write(&page, changed).unwrap();
    let finding = plant.read(Some(&seal));
    assert_eq!(finding.faults, ["page 1: it was changed, or was not signed by this key"]);
    assert_eq!(finding.tries_of("B-2").len(), 1);
    assert_eq!(story_of(&finding, "B-3"), ["B-3 is in no page that can be read"]);
    let refusal = answer(story_of(&finding, "B-2"), &finding).unwrap_err().to_string();
    assert!(
        refusal.ends_with("\npage 1: it was changed, or was not signed by this key"),
        "{refusal}"
    );
}

/// The plant has the key of its bench: it can write another register, where nothing ever leaked. The carmaker has the seal of the true one.
#[test]
fn breaking_a_register_written_again_does_not_have_the_seal_that_was_sent() {
    let (mut plant, seal) = two_shifts();
    fs::remove_dir_all(plant.register()).unwrap();
    plant.limits(LIMITS);
    for part in ["B-1", "B-2", "B-3"] {
        plant.record(part, GOOD).unwrap();
    }
    plant.close();
    assert_eq!(plant.read(None).faults, [""; 0]);
    let expected =
        "no page has the seal that you kept: the end was cut, or the register was written again";
    assert_eq!(plant.read(Some(&seal)).faults, [expected]);
}

/// Signed with the key of the bench, for something else than a bench.
#[test]
fn breaking_a_signed_page_that_a_bench_did_not_write_is_refused() {
    let not_ours = "page 1: it is signed, and a line of it is not one of a test bench";
    for lines in [
        "all is well",
        "2027-03-02 06:00:40 test B-1 leak=1",
        "2027-03-02 06:00:40 limits leak=0..2\n2027-03-02 06:01:20 test B-1 noise=1",
    ] {
        let plant = Plant::new();
        let mut book = DayBook::open(&plant.register(), BENCH).unwrap().0;
        lines.lines().for_each(|line| book.add(line).unwrap());
        book.close(&plant.workshop.key).unwrap();
        let finding = plant.read(None);
        assert_eq!(
            (finding.faults, finding.tries.len()),
            (vec![not_ours.to_owned()], 0),
            "{lines}"
        );
    }
}

/// Both ends of the limits are good, and the digits are kept as they were typed.
#[test]
fn neutral_the_way_a_number_is_written_does_not_change_the_answer() {
    let mut plant = Plant::new();
    plant.limits(LIMITS);
    for leak in ["leak_ml_min=2.0", "leak_ml_min=2", "leak_ml_min=2.00", "leak_ml_min=0"] {
        let faults = plant.record("B-1", [GOOD[0], leak, GOOD[2]]).unwrap();
        assert!(faults.is_empty(), "{leak}: {faults:?}");
    }
    let faults = plant.record("B-1", [GOOD[0], "leak_ml_min=2.001", GOOD[2]]).unwrap();
    assert_eq!(faults, ["leak_ml_min 2.001 is not in 0..2.0"]);
}

#[test]
fn inverse_what_the_bench_said_is_what_the_register_says() {
    let mut plant = Plant::new();
    plant.limits(LIMITS);
    let mut said = Vec::new();
    for (part, measures) in [("B-1", GOOD), ("B-2", LEAKING), ("B-2", GOOD), ("B-4", LEAKING)] {
        said.push(plant.record(part, measures).unwrap());
    }
    plant.close();
    let read: Vec<Vec<String>> = plant.read(None).tries.into_iter().map(|one| one.faults).collect();
    assert_eq!(read, said);
}

/// The power goes in the middle of a line, and the bench starts again: the lines before are there, and the limits are still in force.
#[test]
fn derived_a_power_cut_loses_no_try_that_was_answered() {
    let mut plant = Plant::new();
    plant.limits(LIMITS);
    plant.record("B-1", LEAKING).unwrap();
    let lines = plant.register().join("today.lines");
    let mut bytes = fs::read(&lines).unwrap();
    bytes.extend(b"2027-03-02 06:02:00 test B-1 pressu");
    fs::write(&lines, bytes).unwrap();
    plant.record("B-1", GOOD).unwrap();
    plant.close();
    let finding = plant.read(None);
    let tries: Vec<bool> = finding.tries_of("B-1").iter().map(|one| one.is_good()).collect();
    assert_eq!(tries, [false, true]);
}

/// `close … > evening.seal` was said twice on one evening, and the second time left an empty file: nobody had the seal any more.
#[test]
fn breaking_an_evening_that_is_closed_twice_has_its_seal_again() {
    let (plant, seal) = two_shifts();
    let again = |register: &Path| {
        let mut answer = Vec::new();
        let key = plant.workshop.public_key();
        let why = last_seal_again(&mut answer, register, BENCH, &key, "nothing was tried");
        (String::from_utf8(answer).unwrap(), why)
    };
    let seal = hex::encode(&seal);
    let why = format!("nothing was tried since page 2, whose seal is {seal}");
    assert_eq!(again(&plant.register()), (format!("{seal}\n"), why));
    let no_page = "nothing was tried, and no page was closed before".to_owned();
    let another = plant.workshop.stage.at("another");
    fs::create_dir(&another).unwrap();
    assert_eq!(again(&another), (String::new(), no_page));
}
