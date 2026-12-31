use std::fs;

use cold::Measure;
use demonstration::{HOURS, RULE, TRUCK, deliver, journey, play};
use signed_pages::page_file;
use workshop::Workshop;

use super::*;

fn workshop() -> Workshop {
    Workshop::open("cold-chain-test").unwrap()
}

/// The verdict on measures that one probe took from 23:30 on, one for each minute that is given with its temperature.
fn verdict_on(measures: &[(u64, &str)], minutes: u64) -> Verdict {
    let start = clock::seconds_of("2027-06-12 23:30").unwrap();
    let measure = |(minute, celsius): &(u64, &str)| Measure {
        time_seconds: start + minute * 60,
        probe: "probe-1".to_owned(),
        celsius: Celsius::read(celsius).unwrap(),
    };
    let measures: Vec<Measure> = measures.iter().map(measure).collect();
    let workshop = workshop();
    let seal = deliver(&workshop, "truck", &measures).unwrap();
    let rule = Rule { limit: Celsius(-1_500), minutes };
    judge(&workshop.stage.at("truck"), TRUCK, &workshop.public_key(), rule, &seal).unwrap()
}

#[test]
fn passing_a_door_left_open_is_told_and_a_closed_one_is_not() {
    let workshop = workshop();
    let folder = workshop.stage.at("truck");
    let seal = deliver(&workshop, "truck", &journey(true).unwrap()).unwrap();
    let verdict = judge(&folder, TRUCK, &workshop.public_key(), RULE, &seal).unwrap();
    let [warm] = &verdict.too_warm[..] else { panic!("{:?}", verdict.too_warm) };
    assert_eq!(
        (warm.probe.as_str(), warm.minutes(), warm.highest),
        ("probe-3", 42, Some(Celsius(-916)))
    );
    assert_eq!((verdict.measures, verdict.silent.len(), verdict.faults.len()), (HOURS * 240, 0, 0));

    let seal = deliver(&workshop, "closed", &journey(false).unwrap()).unwrap();
    let folder = workshop.stage.at("closed");
    let verdict = judge(&folder, TRUCK, &workshop.public_key(), RULE, &seal).unwrap();
    assert!(verdict.too_warm.is_empty() && verdict.silent.is_empty());
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = stage::Stage::new("cold-chain-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    stage.put("morning.csv", include_str!("sample/morning.csv")).unwrap();
    let (folder, public, secret) = (place("log"), place("van-3.public"), place("van-3.secret"));
    say(&["new-keys", &place("van-3")]).unwrap();
    let recorded = say(&["record", &folder, &secret, &place("morning.csv")]).unwrap();
    assert_eq!(recorded, "24 measures in 2 signed pages");
    let seal = say(&["deliver", &folder, &public]).unwrap();
    let judged = say(&["judge", &folder, &public, "4", "15", &seal]).unwrap_err();
    assert!(
        judged.contains("probe-1: above 4.00 for 25 minutes, from 2027-06-12 08:50, up to 7.30"),
        "{judged}"
    );
    let judged = say(&["judge", &folder, &public, "4", "30", &seal]).unwrap();
    assert!(
        judged.ends_with("never above 4.00 for more than 30 minutes: the cold was kept"),
        "{judged}"
    );
    stage.put("bad.csv", "2027-06-12 11:00,probe-1,2.1\n2027-06-12 11:05,probe-1,\n").unwrap();
    let refused = say(&["record", &folder, &secret, &place("bad.csv")]).unwrap_err();
    assert!(refused.ends_with("line 2: \"\": a temperature is written -18.42"), "{refused}");
}

#[test]
fn breaking_hours_that_were_taken_away() {
    let workshop = workshop();
    let seal = deliver(&workshop, "truck", &journey(true).unwrap()).unwrap();
    let public = workshop.public_key();
    let without =
        workshop.copy_pages("truck", "without", [1, 2, 3, 4, 5, 8, 9, 10].into_iter()).unwrap();
    let verdict = judge(&without, TRUCK, &public, RULE, &seal).unwrap();
    assert_eq!(verdict.faults, ["page 6: it is missing", "page 7: it is missing"]);
    assert_eq!(verdict.silent.iter().map(cold::Stretch::minutes).collect::<Vec<_>>(), [121; 4]);
    let shorter = workshop.copy_pages("truck", "shorter", 1..=5).unwrap();
    let faults = judge(&shorter, TRUCK, &public, RULE, &seal).unwrap().faults;
    assert_eq!(
        faults,
        ["the seal of the delivery is not here: these pages were written again, or cut"]
    );
}

/// The pallet that melts is the one whose probe was unplugged.
#[test]
fn breaking_a_probe_that_is_silent_at_the_start_or_at_the_end_is_told() {
    let workshop = workshop();
    let start = clock::seconds_of("2027-06-12 08:00").unwrap();
    let measure = |probe: &str, minute: u64| Measure {
        time_seconds: start + minute * 60,
        probe: probe.to_owned(),
        celsius: Celsius(-1_900),
    };
    let spoke = [("all-along", 0..180), ("unplugged", 0..60), ("plugged-late", 120..180)];
    let mut measures: Vec<Measure> = spoke
        .iter()
        .flat_map(|(probe, minutes)| minutes.clone().map(|minute| measure(probe, minute)))
        .collect();
    measures.sort_by_key(|measure| measure.time_seconds);
    let seal = deliver(&workshop, "truck", &measures).unwrap();
    let folder = workshop.stage.at("truck");
    let verdict = judge(&folder, TRUCK, &workshop.public_key(), RULE, &seal).unwrap();
    let silent: Vec<(&str, u64)> =
        verdict.silent.iter().map(|silent| (silent.probe.as_str(), silent.minutes())).collect();
    assert_eq!(silent, [("plugged-late", 120), ("unplugged", 120)]);
    assert!(!told(&verdict, RULE).contains("the cold was kept"));
}

#[test]
fn neutral_a_probe_that_speaks_last_five_minutes_before_the_end_is_not_silent() {
    let measures = [(0, "-19"), (5, "-19"), (10, "-19")];
    assert!(verdict_on(&measures, 20).silent.is_empty());
}

#[test]
fn breaking_a_journey_signed_again_after_the_delivery() {
    let workshop = workshop();
    let seal = deliver(&workshop, "truck", &journey(true).unwrap()).unwrap();
    deliver(&workshop, "again", &journey(false).unwrap()).unwrap();
    let again = workshop.stage.at("again");
    let faults = judge(&again, TRUCK, &workshop.public_key(), RULE, &seal).unwrap().faults;
    assert_eq!(
        faults,
        ["the seal of the delivery is not here: these pages were written again, or cut"]
    );
}

#[test]
fn breaking_a_clock_that_was_put_back() {
    let workshop = workshop();
    deliver(&workshop, "truck", &journey(true).unwrap()).unwrap();
    let again = deliver(&workshop, "truck", &journey(false).unwrap()).unwrap_err();
    assert_eq!(
        again,
        "a measure of 2027-06-12 06:00 comes after that of 2027-06-12 15:59, already signed"
    );
    assert_eq!(last_number(&workshop.stage.at("truck")), Ok(HOURS));
}

/// The power went after the first hours of a file: given again, it was refused whole, and the rest of the journey was in no page.
#[test]
fn passing_a_file_that_a_cut_stopped_is_given_again_whole() {
    let workshop = workshop();
    let (folder, public) = (workshop.stage.at("truck"), workshop.public_key());
    let journey = journey(false).unwrap();
    let (before, _) = journey.split_at(journey.len() / 2);
    let logger = || Logger::open(&folder, TRUCK, &public).unwrap();
    logger().record(before, &workshop.key).unwrap();
    let left = logger().not_signed_yet(journey.clone());
    assert_eq!(left, journey[before.len()..]);
    logger().record(&left, &workshop.key).unwrap();
    assert!(logger().not_signed_yet(journey.clone()).is_empty());
    // Another temperature for a minute that is signed is not passed over: it is refused as before.
    let mut changed = journey[0].clone();
    changed.celsius = Celsius(changed.celsius.0 - 1);
    assert_eq!(logger().not_signed_yet(vec![changed.clone()]), [changed.clone()]);
    assert!(logger().record(&[changed], &workshop.key).is_err());
}

#[test]
fn breaking_what_is_no_temperature() {
    for wrong in ["", "-", ".", "1.", "1.234", "+4", "4,5", "NaN", "1e1", "- 4", "\u{664}"] {
        let why = Celsius::read(wrong).unwrap_err();
        assert_eq!(why, format!("{wrong:?}: a temperature is written -18.42"));
    }
    // What the usual probes say before their first measure, and once their cable is cut.
    for wrong in ["85.00", "-127.00", "60.01"] {
        let why = Celsius::read(wrong).unwrap_err();
        assert_eq!(why, format!("{wrong}: no truck is at this temperature, look at the probe"));
    }
    assert!(Measure::read("2027-06-12 14:05,,-18").is_err());
    assert!(Measure::read("2027-06-12 14:05,probe-1").is_err());
    assert_eq!(
        read_measures("\n2027-06-12,p,1\nx").unwrap_err(),
        "line 3: \"x\": a measure is a time, a probe and a temperature"
    );
    // The logger was still writing: 2.6 would be signed as 2.
    assert_eq!(
        read_measures("2027-06-12 09:50,p,2.5\n2027-06-12 09:55,p,2").unwrap_err(),
        "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line"
    );
}

#[test]
fn neutral_what_comes_after_the_delivery_changes_nothing() {
    let workshop = workshop();
    let folder = workshop.stage.at("truck");
    let public = workshop.public_key();
    let measures = journey(false).unwrap();
    let (before, after) = measures.split_at(5 * 240);
    let seal = deliver(&workshop, "truck", before).unwrap();
    let warm: Vec<Measure> =
        after.iter().map(|one| Measure { celsius: Celsius(500), ..one.clone() }).collect();
    deliver(&workshop, "truck", &warm).unwrap();
    let verdict = judge(&folder, TRUCK, &public, RULE, &seal).unwrap();
    assert_eq!((verdict.measures, verdict.too_warm.len(), verdict.faults.len()), (5 * 240, 0, 0));
    // A page after the delivery is nobody's business here.
    fs::write(page_file(&folder, 8), "damaged").unwrap();
    assert!(judge(&folder, TRUCK, &public, RULE, &seal).unwrap().faults.is_empty());
}

#[test]
fn inverse_a_temperature_is_read_as_it_was_written() {
    for hundredths in -6_000..=6_000 {
        assert_eq!(Celsius::read(&Celsius(hundredths).to_string()), Ok(Celsius(hundredths)));
    }
    assert_eq!(
        ["-0.05", "-18.4", "7"].map(|text| Celsius::read(text).unwrap().0),
        [-5, -1_840, 700]
    );
}

#[test]
fn derived_a_warm_time_goes_on_through_midnight_and_through_a_silence() {
    // From 23:50 to 00:20, in two pages, with a measure that is missing for ten minutes.
    let measures: Vec<(u64, &str)> = (0..60)
        .filter(|minute| !(35..45).contains(minute))
        .map(|minute| (minute, if (20..50).contains(&minute) { "-12" } else { "-19" }))
        .collect();
    let verdict = verdict_on(&measures, 20);
    let [warm] = &verdict.too_warm[..] else { panic!("{:?}", verdict.too_warm) };
    assert_eq!(
        (clock::written(warm.from_seconds).as_str(), warm.minutes()),
        ("2027-06-12 23:50", 30)
    );
    let [silent] = &verdict.silent[..] else { panic!("{:?}", verdict.silent) };
    assert_eq!(silent.minutes(), 11);
}

#[test]
fn derived_the_rule_counts_to_the_minute() {
    let warm_for = |minutes: u64| -> Vec<(u64, &'static str)> {
        (0..40)
            .map(|minute| {
                (minute, if (5..5 + minutes).contains(&minute) { "-14.99" } else { "-15" })
            })
            .collect()
    };
    assert!(verdict_on(&warm_for(20), 20).too_warm.is_empty());
    assert_eq!(verdict_on(&warm_for(21), 20).too_warm.len(), 1);
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
