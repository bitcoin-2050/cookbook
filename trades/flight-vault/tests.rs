use std::fs;

use demonstration::{AIRLINE, FLIGHTS, play, recording, three_flights};
use signed_pages::page_file;
use workshop::Workshop;

use super::*;

fn workshop() -> Workshop {
    Workshop::open("flight-vault-test").unwrap()
}

fn at(time: &str) -> u64 {
    seconds_of(time).unwrap()
}

#[test]
fn passing_ten_minutes_are_those_that_were_recorded() {
    let workshop = workshop();
    let vault = three_flights(&workshop, "vault").unwrap();
    let public = workshop.public_key();
    let extract = vault.extract(FLIGHTS[0].0, at("2027-06-12 09:41"), 10, &public).unwrap();
    let minutes = open_extract(&extract, AIRLINE, &public).unwrap();
    assert_eq!(
        (minutes.flight.name.as_str(), minutes.from_seconds),
        (FLIGHTS[0].0, at("2027-06-12 09:41"))
    );
    assert_eq!(minutes.recording.seconds, recording(5_430, 31_000).seconds[21 * 60..31 * 60]);
    assert_eq!(minutes.recording.columns, recording(1, 1).columns);
    // The last minute of this flight has thirty seconds.
    let end = vault.extract(FLIGHTS[0].0, at("2027-06-12 10:49"), 10, &public).unwrap();
    assert_eq!(open_extract(&end, AIRLINE, &public).unwrap().recording.seconds.len(), 90);
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = stage::Stage::new("flight-vault-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    let csv = include_str!("sample/short-flight.csv");
    stage.put("flight.csv", csv).unwrap();
    let (vault, secret, public) =
        (place("vault"), place("heron-air.secret"), place("heron-air.public"));
    say(&["new-airline", &place("heron-air")]).unwrap();
    let seal = say(&[
        "add",
        &vault,
        &secret,
        "aircraft-12_flight-1047",
        "2027-06-12 09:20",
        &place("flight.csv"),
    ])
    .unwrap();
    let extract = place("minutes");
    let given = say(&[
        "extract",
        &vault,
        &public,
        "aircraft-12_flight-1047",
        "2027-06-12 09:21",
        "2",
        &extract,
    ])
    .unwrap();
    assert!(given.contains("minutes: ") && given.contains(" bytes, to give with "), "{given}");
    let told = say(&["open", &extract, &public, &place("minutes.csv")]).unwrap();
    assert_eq!(
        told,
        "120 seconds of aircraft-12_flight-1047 from 2027-06-12 09:21, as heron-air recorded them"
    );
    let lines: Vec<&str> = csv.lines().collect();
    let expected = [&lines[..1], &lines[61..181]].concat().join("\n") + "\n";
    assert_eq!(fs::read_to_string(stage.at("minutes.csv")).unwrap(), expected);
    assert_eq!(say(&["inspect", &vault, &public, &seal]).unwrap(), "1 flight as recorded");
    let nobody = say(&[
        "extract",
        &vault,
        &public,
        "aircraft-12_flight-1047",
        "2027-06-12 09:24",
        "2",
        &place("x"),
    ]);
    assert_eq!(
        nobody.unwrap_err(),
        "no flight aircraft-12_flight-1047 was in the air on 2027-06-12 09:24"
    );
    fs::write(stage.at("vault/000001.flight"), "nothing").unwrap();
    let bad = say(&["inspect", &vault, &public, &seal]).unwrap_err();
    assert_eq!(
        bad,
        "0 flights as recorded\npage 1: aircraft-12_flight-1047: minute 0 is not the one that was recorded"
    );
}

#[test]
fn breaking_an_extract_that_somebody_changed() {
    let workshop = workshop();
    let vault = three_flights(&workshop, "vault").unwrap();
    let public = workshop.public_key();
    let extract = vault.extract(FLIGHTS[0].0, at("2027-06-12 09:41"), 3, &public).unwrap();
    let refused = |extract: &str| open_extract(extract, AIRLINE, &public).unwrap_err();
    let parts: Vec<&str> = extract.split("\n\n").collect();
    let [head, first, second, third] = parts[..] else { panic!("{}", parts.len()) };
    assert_eq!(refused(&[head, first, third].join("\n\n")), "minute 22 is missing");
    assert_eq!(refused(&[head, second, first, third].join("\n\n")), "minute 23 is missing");
    // A true minute, under the number of another one.
    let renamed = second.replace("minute 22", "minute 21");
    assert_eq!(
        refused(&[head, &renamed].join("\n\n")),
        "minute 21 is not the one that was recorded"
    );
    let mut lines: Vec<String> = first.lines().map(str::to_owned).collect();
    let digit = if lines[1].ends_with('0') { "1" } else { "0" };
    let last = lines[1].len() - 1;
    lines[1].replace_range(last.., digit);
    assert_eq!(
        refused(&[head, &lines.join("\n")].join("\n\n")),
        "minute 21 is not the one that was recorded"
    );
    assert_eq!(refused(head), "there is no minute in it");
    assert_eq!(refused("a letter"), "these are no minutes of a flight");
    let other = vault.extract(FLIGHTS[2].0, at("2027-06-13 08:01"), 1, &public).unwrap();
    let theirs = other.split("\n\n").nth(1).unwrap();
    assert_eq!(refused(&[head, theirs].join("\n\n")), "minute 21 is not the one that was recorded");
    let strangers = Workshop::open("another-airline").unwrap();
    let false_one = three_flights(&strangers, "vault").unwrap();
    let false_one = false_one
        .extract(FLIGHTS[0].0, at("2027-06-12 09:41"), 1, &strangers.public_key())
        .unwrap();
    assert_eq!(refused(&false_one), "the page: it was changed, or was not signed by this key");
    assert_eq!(
        open_extract(&extract, "red-air", &public).unwrap_err(),
        "the page: it is of heron-air, not of red-air"
    );
}

#[test]
fn breaking_everything_that_a_hand_can_do_in_the_vault() {
    let workshop = workshop();
    let vault = three_flights(&workshop, "vault").unwrap();
    let public = workshop.public_key();
    let kept = vault.last_seal(&public).unwrap();
    let file = |name: &str| workshop.stage.at(&format!("vault/{name}"));
    let faults = || vault.inspect(&public, Some(&kept)).unwrap().1;
    assert!(faults().is_empty());
    // Two flights change places, with their lists: each page still names its own.
    for ending in ["flight", "list"] {
        fs::rename(file(&format!("000001.{ending}")), file("aside")).unwrap();
        fs::rename(file(&format!("000003.{ending}")), file(&format!("000001.{ending}"))).unwrap();
        fs::rename(file("aside"), file(&format!("000003.{ending}"))).unwrap();
    }
    let not_the_one = |page, flight: usize| {
        format!("page {page}: {}: minute 0 is not the one that was recorded", FLIGHTS[flight].0)
    };
    assert_eq!(faults(), [not_the_one(1, 0), not_the_one(3, 2)]);
    let refused = vault.extract(FLIGHTS[0].0, at("2027-06-12 09:41"), 1, &public).unwrap_err();
    assert_eq!(refused, "minute 21 is not the one that was recorded");
    // A flight whose page is damaged is not a flight that never was.
    fs::write(page_file(&workshop.stage.at("vault"), 2), "nothing").unwrap();
    let lost = vault.extract(FLIGHTS[1].0, at("2027-06-12 14:30"), 1, &public).unwrap_err();
    assert_eq!(
        lost.lines().next(),
        Some("no flight aircraft-07_flight-2210 was in the air on 2027-06-12 14:30")
    );
    assert!(lost.contains("\npage 2: ") && lost.ends_with(": it may be this one"), "{lost}");
    let older = [1; 32];
    let told = vault.inspect(&public, Some(&older)).unwrap().1;
    assert!(told.contains(
        &"the seal that you kept is not here: flights are gone, or this is an old vault".to_owned()
    ));
}

#[test]
fn breaking_a_table_that_is_no_recording() {
    let refused = |csv: &str| Recording::read(csv).unwrap_err();
    assert_eq!(refused("altitude\n1\n2.5"), "line 3: a whole number is expected");
    assert_eq!(refused("altitude,speed\n1,2\n3"), "line 3: 1 number, for 2 titles");
    assert_eq!(refused("altitude"), "there is no second in it");
    assert_eq!(
        refused("altitude\n3141\n314"),
        "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line"
    );
    for title in ["", "altitude,", "alti tude", "line\u{0}"] {
        assert_eq!(
            refused(&format!("{title}\n1")),
            "the first line has the titles, in letters, digits and _"
        );
    }
    let workshop = workshop();
    let vault = Vault::at(&workshop.stage.at("vault"), AIRLINE);
    let why = vault.add("two\nlines", 0, &recording(60, 100), &workshop.key).unwrap_err();
    assert!(why.ends_with("a flight is named with letters, digits, - and _"), "{why}");
}

#[test]
fn breaking_a_piece_that_opens_to_something_else() {
    let piece = &recording(60, 1_000).pieces().unwrap()[0];
    assert!(recording::open_piece(piece, 6, 60).is_ok());
    let level = bitcoin2050_zstd::CompressionLevel::new(3).unwrap();
    let options = bitcoin2050_zstd::EncoderOptions::new(level);
    let large = bitcoin2050_zstd::compress(&vec![0; 100 << 20], &options);
    // Ten kilobytes that would open to a hundred megabytes, then the wrong numbers of columns and of seconds.
    for (piece, columns, seconds) in
        [(&large, 6, 60), (piece, 7, 60), (piece, 5, 60), (piece, 6, 61), (&Vec::new(), 6, 60)]
    {
        assert_eq!(
            recording::open_piece(piece, columns, seconds).unwrap_err(),
            "this minute cannot be read"
        );
    }
}

#[test]
fn neutral_a_flight_more_changes_nothing_of_the_others() {
    let workshop = workshop();
    let vault = three_flights(&workshop, "vault").unwrap();
    let public = workshop.public_key();
    let extract = || vault.extract(FLIGHTS[1].0, at("2027-06-12 14:30"), 2, &public).unwrap();
    let (before, kept) = (extract(), vault.last_seal(&public).unwrap());
    vault
        .add("aircraft-31_flight-7", at("2027-06-14 10:00"), &recording(600, 5_000), &workshop.key)
        .unwrap();
    assert_eq!(extract(), before);
    assert_eq!(vault.inspect(&public, Some(&kept)), Ok((4, Vec::new())));
}

#[test]
fn inverse_numbers_of_every_size_come_back() {
    let columns = vec!["a".to_owned(), "b".to_owned()];
    let extremes = [0, 1, -1, i64::MAX, i64::MIN, 63, 64, -65, 1 << 40];
    let seconds =
        (0..150).map(|second| vec![extremes[second % 9], extremes[second * 5 % 7]]).collect();
    let recording = Recording { columns, seconds };
    let pieces = recording.pieces().unwrap();
    assert_eq!(pieces.len(), 3);
    let mut back = Vec::new();
    for (piece, seconds) in pieces.iter().zip([60, 60, 30]) {
        back.extend(recording::open_piece(piece, 2, seconds).unwrap());
    }
    assert_eq!(back, recording.seconds);
    assert_eq!(Recording::read(&recording.csv()), Ok(recording));
}

#[test]
fn derived_ten_minutes_say_nothing_of_the_rest_of_the_flight() {
    let workshop = workshop();
    let vault = three_flights(&workshop, "vault").unwrap();
    let extract =
        vault.extract(FLIGHTS[0].0, at("2027-06-12 09:41"), 1, &workshop.public_key()).unwrap();
    let list = fs::read_to_string(workshop.stage.at("vault/000001.list")).unwrap();
    let salts: Vec<&str> = list.lines().skip(1).filter_map(|line| line.get(..64)).collect();
    let given = salts.iter().filter(|salt| extract.contains(**salt)).count();
    assert_eq!((salts.len() >= 91, given), (true, 1));
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
