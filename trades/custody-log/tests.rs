use std::fs;

use demonstration::{Laboratory, MEMORY, PHONE, act, lines_of, play, two_years, with_new_digests};

use super::*;

const TEAM: [&str; 4] = ["ana", "ben", "chloe", "david"];

/// The laboratory after two years, and the seal of the last act.
fn after_two_years() -> (Laboratory, [u8; 32]) {
    let laboratory = Laboratory::open(&TEAM).unwrap();
    let seal = two_years(&laboratory, "log").unwrap();
    (laboratory, seal)
}

/// What `check` answers to a log that somebody shows, without the place of the file.
fn shown(laboratory: &Laboratory, log: &str, seal: &[u8; 32]) -> Result<String, String> {
    let path = laboratory.stage.put("shown", log)?;
    let answer = check(&path, &laboratory.people()?, seal);
    let answer = answer.map(|(custody, place)| told(&custody, place));
    answer.map_err(|why| why.replace(&format!("{}: ", path.display()), ""))
}

fn refusal(laboratory: &Laboratory, act: Act) -> String {
    laboratory.add("log", act).unwrap_err()
}

#[test]
fn passing_two_years_say_who_has_it_and_that_it_is_the_same() {
    let (laboratory, seal) = after_two_years();
    let log = fs::read_to_string(laboratory.stage.at("log")).unwrap();
    let answer = shown(&laboratory, &log, &seal).unwrap();
    assert_eq!(
        answer,
        "2027-03-02 09:14  phone-17 taken by ana, ben saw it\n\
         2027-03-02 17:40  phone-17 handed by ana to chloe\n\
         2027-04-11 10:02  phone-17 opened by chloe, david saw it: the same content as on the first day\n\
         2029-02-19 08:30  phone-17 handed by chloe to david\n\
         phone-17 is with david\n\
         4 acts, each signed by two people, up to that of your seal"
    );
}

#[test]
fn passing_the_commands_of_the_page() {
    let laboratory = Laboratory::open(&["ana", "ben"]).unwrap();
    let stage = &laboratory.stage;
    stage.put("copy.bin", MEMORY).unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let (log, people, copy) = (place("log"), place("people"), place("copy.bin"));
    let (ana, ben) = (place("ana.secret"), place("ben.secret"));
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };

    let taken = say(&["taken", &log, &people, PHONE, &copy, &ana, &ben]).unwrap();
    assert!(taken.ends_with("phone-17 taken by ana, ben saw it"), "{taken}");
    stage.put("minutes.txt", say(&["seal", &log, &people]).unwrap() + "\n").unwrap();
    say(&["opened", &log, &people, PHONE, &copy, &ana, &ben]).unwrap();
    say(&["returned", &log, &people, PHONE, &ana, &ben]).unwrap();
    let answer = say(&["check", &log, &people, &place("minutes.txt")]).unwrap();
    let end = "phone-17 was returned\n3 acts, each signed by two people, 2 of them since your seal";
    assert!(answer.ends_with(end), "{answer}");
    assert_eq!(say(&["handed", &log, &people, PHONE, &copy, &ana, &ben]).unwrap_err(), USAGE);
}

/// Two clerks write at the same moment. The one that waits for its turn had looked at the clock before: "put the clock right first", with a clock that is right.
#[test]
fn neutral_an_act_that_waited_for_its_turn_has_the_hour_of_its_turn() {
    let laboratory = Laboratory::open(&["ana", "ben"]).unwrap();
    let stage = &laboratory.stage;
    stage.put("copy.bin", MEMORY).unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let words = |exhibit: &str| -> Vec<OsString> {
        let (ana, ben) = (place("ana.secret"), place("ben.secret"));
        let words =
            ["taken", &place("log"), &place("people"), exhibit, &place("copy.bin"), &ana, &ben];
        words.iter().map(OsString::from).collect()
    };
    let mut log = Log::open(&stage.at("log"), laboratory.people().unwrap()).unwrap();
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| run(&words("phone-2")).map_err(|error| error.to_string()));
        std::thread::sleep(std::time::Duration::from_millis(1_100)); // a second is what an act counts in
        let first = Act {
            kind: Kind::Taken,
            exhibit: "phone-1".to_owned(),
            time_seconds: now_seconds().unwrap(),
            holder: "ana".to_owned(),
            other: "ben".to_owned(),
            content: Some(hash_of(&stage.at("copy.bin")).unwrap().1),
        };
        log.add(first, laboratory.key("ana").unwrap(), laboratory.key("ben").unwrap()).unwrap();
        drop(log);
        let answer = waits.join().unwrap().unwrap();
        assert!(answer.ends_with("phone-2 taken by ana, ben saw it"), "{answer}");
    });
}

#[test]
fn breaking_a_name_that_was_changed() {
    let (laboratory, seal) = after_two_years();
    let lines = lines_of(&laboratory.stage.at("log")).unwrap();
    let changed: Vec<String> = lines.iter().map(|line| line.replace("chloe", "ben")).collect();
    let as_they_are = format!("{}{}\n", journal::FIRST_LINE, changed.join("\n"));
    assert_eq!(
        shown(&laboratory, &as_they_are, &seal).unwrap_err(),
        "act 2: it was changed, or an act was added or removed before it"
    );
    let refused = shown(&laboratory, &with_new_digests(&changed), &seal).unwrap_err();
    assert_eq!(refused, "act 2: ana did not sign this");
}

#[test]
fn breaking_an_act_that_was_taken_away() {
    let (laboratory, seal) = after_two_years();
    let lines = lines_of(&laboratory.stage.at("log")).unwrap();
    let without_the_opening = with_new_digests(&[&lines[..2], &lines[3..]].concat());
    let refused = shown(&laboratory, &without_the_opening, &seal).unwrap_err();
    assert_eq!(refused, "act 3: chloe did not sign this");
    let refused = shown(&laboratory, &with_new_digests(&lines[..3]), &seal).unwrap_err();
    assert_eq!(
        refused,
        "the act of your seal is not here: the end was cut, or this is another log"
    );
}

#[test]
fn breaking_an_act_that_is_said_again() {
    let laboratory = Laboratory::open(&TEAM).unwrap();
    two_years(&laboratory, "log").unwrap();
    let back = act(Kind::Handed, "2029-02-19 08:30", ["david", "chloe"], None).unwrap();
    let seal = laboratory.add("log", back).unwrap();
    // Chloe has it again: the act where she gave it to David would be true once more, but it was signed for another place.
    let mut lines = lines_of(&laboratory.stage.at("log")).unwrap();
    lines.push(lines[3].clone());
    let refused = shown(&laboratory, &with_new_digests(&lines), &seal).unwrap_err();
    assert_eq!(refused, "act 6: chloe did not sign this");
}

#[test]
fn breaking_a_log_written_again_with_other_keys() {
    let (laboratory, seal) = after_two_years();
    let (strangers, _) = after_two_years();
    let theirs = fs::read_to_string(strangers.stage.at("log")).unwrap();
    assert_eq!(shown(&laboratory, &theirs, &seal).unwrap_err(), "act 1: ana did not sign this");
}

#[test]
fn breaking_who_may_not_act() {
    let (laboratory, _) = after_two_years();
    let day = "2029-03-01";
    let refused =
        |kind, people, content| refusal(&laboratory, act(kind, day, people, content).unwrap());
    let alone = refused(Kind::Opened, ["david", "david"], Some(MEMORY));
    assert_eq!(alone, "an act takes two people, and david is alone");
    let not_theirs = refused(Kind::Handed, ["ana", "ben"], None);
    assert_eq!(not_theirs, "phone-17 is with david, not with ana");
    assert_eq!(refused(Kind::Taken, ["ana", "ben"], Some(MEMORY)), "phone-17 was taken already");
    let blind = refused(Kind::Opened, ["david", "ben"], None);
    assert_eq!(blind, "the content is told when somebody sees it, and only then");
    let other = Act {
        exhibit: "phone-18".to_owned(),
        ..act(Kind::Handed, day, ["david", "ben"], None).unwrap()
    };
    assert_eq!(refusal(&laboratory, other), "phone-18 was never taken");
    // An invisible letter would make two exhibits of one for whoever reads the page.
    let twin = Act {
        exhibit: "phone-17\u{200b}".to_owned(),
        ..act(Kind::Taken, day, ["ana", "ben"], Some(MEMORY)).unwrap()
    };
    assert!(
        refusal(&laboratory, twin)
            .ends_with("an exhibit is written with letters, digits, - _ and .")
    );

    laboratory.add("log", act(Kind::Returned, day, ["david", "ben"], None).unwrap()).unwrap();
    assert_eq!(refused(Kind::Handed, ["david", "ben"], None), "phone-17 was returned");
}

#[test]
fn breaking_a_key_under_a_borrowed_name() {
    let laboratory = Laboratory::open(&TEAM).unwrap();
    let taken = act(Kind::Taken, "2027-03-02", ["ana", "ben"], Some(MEMORY)).unwrap();
    let mut log = Log::open(&laboratory.stage.at("log"), laboratory.people().unwrap()).unwrap();
    let ana = laboratory.key("ana").unwrap();
    assert_eq!(log.add(taken.clone(), ana, ana).unwrap_err(), "ben did not sign this");
    let with_eve = Act { other: "eve".to_owned(), ..taken };
    assert_eq!(log.add(with_eve, ana, ana).unwrap_err(), "eve is nobody that you know");
    assert_eq!(lines_of(&laboratory.stage.at("log")).unwrap().len(), 0);
}

#[test]
fn breaking_an_act_dated_before_the_last_one() {
    let (laboratory, _) = after_two_years();
    let last_year = act(Kind::Handed, "2028-02-20 11:00", ["david", "ben"], None).unwrap();
    assert_eq!(
        refusal(&laboratory, last_year),
        "it is dated before the last act: put the clock right first"
    );
}

#[test]
fn neutral_another_content_is_told_and_changes_nothing_else() {
    let (laboratory, _) = after_two_years();
    let other = act(Kind::Opened, "2029-03-01", ["david", "ben"], Some(b"something else")).unwrap();
    let seal = laboratory.add("log", other).unwrap();
    let log = fs::read_to_string(laboratory.stage.at("log")).unwrap();
    let answer = shown(&laboratory, &log, &seal).unwrap();
    let line = "opened by david, ben saw it: THE CONTENT IS NOT THAT OF THE FIRST DAY\nphone-17 is with david\n";
    assert!(answer.contains(line), "{answer}");
}

#[test]
fn neutral_a_person_more_in_the_folder_changes_no_answer() {
    let (laboratory, seal) = after_two_years();
    let log = fs::read_to_string(laboratory.stage.at("log")).unwrap();
    let before = shown(&laboratory, &log, &seal);
    let newcomers = Laboratory::open(&["eve"]).unwrap();
    let place = laboratory.stage.at("people/eve.public");
    fs::copy(newcomers.stage.at("people/eve.public"), place).unwrap();
    assert_eq!(shown(&laboratory, &log, &seal), before);
}

#[test]
fn inverse_what_was_written_is_read_back_and_half_a_line_goes_away() {
    let (laboratory, seal) = after_two_years();
    let path = laboratory.stage.at("log");
    let whole = fs::read_to_string(&path).unwrap();
    let cut = format!("{whole}{}", &whole[whole.len() - 500..whole.len() - 1]);
    assert_eq!(shown(&laboratory, &cut, &seal).unwrap_err(), "act 5: it was cut");
    fs::write(&path, cut).unwrap();
    let log = Log::open(&path, laboratory.people().unwrap()).unwrap();
    assert_eq!(log.custody.acts[2].content, Some(bitcoin2050_primitives::Sha256::digest(MEMORY)));
    assert_eq!(log.custody.seals.last(), Some(&seal));
    drop(log);
    assert_eq!(fs::read_to_string(&path).unwrap(), whole);
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}

#[test]
fn derived_a_seal_is_read_from_the_minutes_as_from_a_word() {
    let (laboratory, seal) = after_two_years();
    let digits = hex::encode(&seal);
    let minutes = laboratory.stage.put("minutes.txt", format!("{digits}\r\n")).unwrap();
    assert_eq!(seal_from(&digits), Ok(seal));
    assert_eq!(seal_from(minutes.to_str().unwrap()), Ok(seal));
    let short = laboratory.stage.put("short.txt", &digits[1..]).unwrap();
    let why = seal_from(short.to_str().unwrap()).unwrap_err();
    assert!(why.ends_with("a seal has 64 hexadecimal digits"), "{why}");
}
