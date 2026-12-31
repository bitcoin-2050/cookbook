use std::thread;

use clock::seconds_of;
use demonstration::{NORTH, Network, SOUTH, day_of, play};
use lists::Printer;
use readings::{Contradiction, DaySums, Reading};
use stage::Stage;

use super::*;

const SAMPLE: &str = include_str!("sample/lakeside.csv");

fn network() -> Network {
    Network::open().unwrap()
}

fn say(words: &[&str]) -> Result<String, String> {
    let words: Vec<OsString> = words.iter().map(OsString::from).collect();
    run(&words).map_err(|error| error.to_string())
}

#[test]
fn passing_the_commands_of_the_page() {
    let network = network();
    let stage = &network.office.stage;
    let place = |name: &str| stage.at(name).display().to_string();
    network.office.friend(NORTH).unwrap();
    let file = place("today.csv");
    fs::write(&file, SAMPLE).unwrap();
    let address = network.office.address.to_string();
    let (secret, public) = (place("post-07.secret"), place("office.public"));
    let ask = |verb: &str| say(&[verb, &address, &secret, &public, &file]);
    assert_eq!(ask("send").unwrap(), "12 new, 0 known");
    assert_eq!(ask("send").unwrap(), "0 new, 12 known");
    let closed = "2026-06-12: closed, both ends have the same 12 readings";
    assert_eq!(ask("close").unwrap(), closed);
    fs::write(&file, SAMPLE.replace("887081", "880081")).unwrap();
    let meter = "meter 4712, 2026-06-12 09:30: 880081 Wh, and 887081 Wh is kept";
    assert_eq!(ask("close").unwrap_err(), format!("2026-06-12: OPEN\n  {meter}"));
    assert_eq!(ask("send").unwrap_err(), format!("0 new, 11 known\n{meter}"));
    // Two programs never have the same folder.
    let folder = place("centre-of-readings");
    assert!(say(&["table", &folder]).unwrap_err().contains(&folder));
    let table = network.table().unwrap();
    assert_eq!(table, "post-07  12 readings  3 meters  1.436 kWh  closed");
}

#[test]
fn passing_only_the_drawer_that_differs_is_said_again() {
    let network = network();
    let north = network.office.friend(NORTH).unwrap();
    let day = day_of(1..=50);
    network.send(&north, &day[1..]);
    let evening = network.call(network.office.address, &north, |line| line.close(&day)).unwrap();
    let whole = Evening::Closed { readings: day.len() as u64, drawers_said_again: 1 };
    assert_eq!(evening, [(day[0].day(), whole)]);
    // A post that sent nothing all day: the evening is enough.
    let south = network.office.friend(SOUTH).unwrap();
    assert!(
        network.close(&south, &day).starts_with("closed, both ends have the same 4800 readings")
    );
}

#[test]
fn breaking_an_index_that_changed_replaces_nothing() {
    let network = network();
    let north = network.office.friend(NORTH).unwrap();
    let day = day_of(1..=3);
    network.send(&north, &day);
    let mut other = day.clone();
    other[7].index_wh += 1;
    let contradiction = Contradiction { said: other[7], kept_wh: day[7].index_wh };
    let evening = network.call(network.office.address, &north, |line| line.close(&other)).unwrap();
    let open = Evening::Open { contradicted: vec![contradiction], only_at_the_centre: 0 };
    assert_eq!(evening, [(day[0].day(), open)]);
    assert!(network.close(&north, &day).starts_with("closed"));
    // Said every evening, it is one alarm, also after a restart.
    network.close(&north, &other);
    let alarm = format!("{NORTH}: {contradiction}\n");
    assert_eq!(network.alarms("centre-of-readings").unwrap(), alarm);
    // Twice in one message, with two indexes: the first one is kept.
    let south = network.office.friend(SOUTH).unwrap();
    let kept = network.send(&south, &[day[7], other[7], day[7]]);
    assert_eq!(kept, format!("1 new, 1 known\n{contradiction}"));
}

/// The largest index less the smallest one gave 9.095 kWh for a meter that counted 0.155.
#[test]
fn breaking_a_meter_that_was_replaced_is_not_counted_and_is_named() {
    let network = network();
    let north = network.office.friend(NORTH).unwrap();
    let indexes = |meter: u64, indexes: [u64; 4]| -> Vec<Reading> {
        let of_the_day = day_of(meter..=meter).into_iter().zip(indexes);
        of_the_day.map(|(reading, index_wh)| Reading { index_wh, ..reading }).collect()
    };
    let replaced = indexes(4_711, [9_000, 9_100, 5, 60]);
    let sound = indexes(4_712, [500, 500, 510, 655]);
    network.send(&north, &[replaced, sound].concat());
    assert_eq!(
        network.table().unwrap(),
        "post-07  8 readings  2 meters  0.155 kWh  OPEN  NOT COUNTED, the index went back: meter 4711"
    );
}

#[test]
fn breaking_a_folder_whose_name_has_a_wrong_letter_is_not_an_empty_table() {
    let stage = Stage::new("meter-readings-wrong-name").unwrap();
    let absent = stage.at("jnue");
    let said = say(&["table", &absent.display().to_string()]).unwrap_err();
    assert_eq!(
        said,
        format!("{}: nothing is kept here: is this the right folder?", absent.display())
    );
    assert!(!absent.exists());
}

#[test]
fn breaking_the_key_of_one_post_says_nothing_of_the_meters_of_another() {
    let network = network();
    let (north, south) =
        (network.office.friend(NORTH).unwrap(), network.office.friend(SOUTH).unwrap());
    let day = day_of(1..=2);
    network.send(&north, &day);
    network.close(&north, &day);
    let zero: Vec<Reading> = day.iter().map(|one| Reading { index_wh: 0, ..*one }).collect();
    assert_eq!(network.send(&south, &zero), "192 new, 0 known");
    let table = network.table().unwrap();
    assert_eq!(table.lines().next(), Some("post-07  192 readings  2 meters  5.989 kWh  closed"));
    assert_eq!(table.lines().last(), Some("post-12  192 readings  2 meters  0.000 kWh  OPEN"));
    let stranger = network.office.stranger("stranger").unwrap();
    assert_eq!(network.send(&stranger, &day), CallError::Refused.to_string());
}

#[test]
fn breaking_an_hour_that_has_not_come_keeps_nothing_of_the_message() {
    let network = network();
    let north = network.office.friend(NORTH).unwrap();
    let mut day = day_of(1..=1);
    // The clock of the centre says five minutes past midnight: a quarter more is a clock that is early.
    let last = day[95];
    day.push(Reading { quarter: last.quarter + 2, ..last });
    assert_eq!(network.send(&north, &day), "97 new, 0 known");
    let to_come = Reading { quarter: last.quarter + 3, ..last };
    let said = network.send(&north, &[Reading { meter: 2, ..last }, to_come]);
    assert!(
        said.ends_with("meter 1, 2027-06-13 00:30: 3947 Wh: this hour has not come yet"),
        "{said}"
    );
    assert!(network.table().unwrap().contains("  1 meter  "));
}

#[test]
fn breaking_what_a_known_post_could_say_to_harm() {
    let network = network();
    let north = network.office.friend(NORTH).unwrap();
    let refused = |word: &str, bytes: &[u8]| {
        let mut call = network.office.call(&north, network.office.address).unwrap();
        call.hear("secret").unwrap();
        call.say(word, bytes).unwrap();
        match call.hear_any() {
            Err(CallError::Declined(why)) => why,
            Err(other) => other.to_string(),
            Ok((word, _)) => format!("{word:?}, and nothing refused"),
        }
    };
    let good = day_of(1..=1)[0];
    let too_much = Reading { index_wh: u64::MAX, ..good }.to_bytes();
    for message in [&good.to_bytes()[..19], &[7; 21], &too_much] {
        assert_eq!(refused("readings", message), "these are no readings");
    }
    let printer = Printer::new().unwrap();
    let nothing = DaySums::default().text();
    for sums in ["", "0", "0\n", &format!("0\n{}", &nothing[67..]), &format!("-1\n{nothing}")] {
        assert_eq!(refused("close", sums.as_bytes()), "these are no sums of a day", "{sums}");
    }
    let huge = nothing.replace(" 0\n", &format!(" {}\n", u64::MAX));
    assert_eq!(refused("close", format!("0\n{huge}").as_bytes()), "these are no sums of a day");
    assert_eq!(
        refused("close", format!("0\n{nothing}").as_bytes()),
        "nobody has a reading of this day"
    );
    assert_eq!(refused("erase", b""), "readings, or a day to close");
    // Sums that were made with another secret are another day.
    let sums = DaySums::of(&[good], &printer);
    network.send(&north, &[good]);
    let mut call = network.office.call(&north, network.office.address).unwrap();
    call.hear("secret").unwrap();
    call.say("close", format!("{}\n{}", good.day(), sums.text()).as_bytes()).unwrap();
    assert_eq!(call.hear_any().unwrap().0, "differs");
    assert_eq!(network.table().unwrap(), "post-07  1 reading  1 meter  0.000 kWh  OPEN");
}

#[test]
fn breaking_a_table_with_a_line_that_is_no_reading() {
    let refused = |table: &str| Reading::read_all(table).unwrap_err();
    let title = "meter,time,index_wh";
    assert_eq!(refused(""), format!("line 1: {title} are expected"));
    assert_eq!(refused("4711,2027-06-12 09:15,1"), format!("line 1: {title} are expected"));
    for (line, why) in [
        ("4711,2027-06-12 09:15", "meter,time,index_wh are expected"),
        ("4711,2027-06-12 09:16,1", "2027-06-12 09:16 is no quarter of an hour"),
        ("-1,2027-06-12 09:15,1", "\"-1\" is no number"),
        ("4711,2027-06-12 09:15,1.5", "\"1.5\" is no number"),
        ("4711,2027-06-12 09:15,1000000000000001", "1000000000000001 Wh is too much for a meter"),
    ] {
        assert_eq!(
            refused(&format!("{title}\n4711,2027-06-12 09:00,1\n{line}\n")),
            format!("line 3: {why}")
        );
    }
    assert!(refused(&format!("{title}\n4711,2027-02-30 09:15,1")).starts_with("line 2: "));
    assert_eq!(
        refused(&format!("{title}\n4711,2027-06-12 09:15,2045")),
        "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line"
    );
}

#[test]
fn neutral_the_order_and_the_repetitions_change_nothing() {
    let network = network();
    let north = network.office.friend(NORTH).unwrap();
    let lines: Vec<&str> = SAMPLE.lines().collect();
    let repeated: Vec<&str> = lines[1..].iter().rev().chain(&lines[1..]).copied().collect();
    let repeated =
        Reading::read_all(&format!("{}\r\n{}\r\n", lines[0], repeated.join("\r\n"))).unwrap();
    let whole = Reading::read_all(SAMPLE).unwrap();
    assert_eq!(repeated, whole);
    network.send(&north, &whole);
    network.close(&north, &whole);
    let before = network.table().unwrap();
    let mut backwards = whole.clone();
    backwards.reverse();
    assert_eq!(network.send(&north, &[&backwards[..], &whole[..]].concat()), "0 new, 24 known");
    assert!(network.close(&north, &backwards).starts_with("closed"));
    assert_eq!(network.table().unwrap(), before);
}

#[test]
fn inverse_what_leaves_is_what_arrives() {
    let day = day_of(5..=6);
    let bytes: Vec<u8> = day.iter().flat_map(|reading| reading.to_bytes()).collect();
    assert_eq!(Reading::from_message(&bytes), Some(day.clone()));
    let table: String = SAMPLE.to_owned();
    let read = Reading::read_all(&table).unwrap();
    assert_eq!(read[1].to_string(), "meter 4711, 2026-06-12 09:15: 1250520 Wh");
    let kept =
        Kept { new: 3, known: 2, contradicted: vec![Contradiction { said: day[0], kept_wh: 17 }] };
    assert_eq!(Kept::read("3 2\n5 2014176 5000 17\n"), Some(kept));
    for damaged in ["", "3", "3 2 1", "3 2\n5 2014176 5000", "3 2\n5 5000000000 1 1"] {
        assert_eq!(Kept::read(damaged), None, "{damaged}");
    }
}

/// The centre starts again, with another secret: every sum is made again from what is on the disk.
#[test]
fn derived_after_a_restart_the_same_day_is_still_closed() {
    let stage = Stage::new("meter-readings-restart").unwrap();
    let folder = stage.at("folder");
    fs::create_dir_all(&folder).unwrap();
    let day = day_of(1..=20);
    let now = seconds_of("2027-06-13 00:05").unwrap();
    let mut before = Centre::open(&folder).unwrap();
    before.keep("a post", &day, now).unwrap();
    let wrong = Reading { index_wh: 1, ..day[3] };
    before.keep("a post", &[wrong], now).unwrap();
    let sums = |centre: &Centre| DaySums::of(&day, centre.printer()).text();
    let sums_before = sums(&before);
    assert_eq!(before.close("a post", day[0].day(), &sums_before), Ok(None));
    let table = before.table().unwrap();
    drop(before);
    let mut after = Centre::open(&folder).unwrap();
    assert_ne!(sums(&after), sums_before);
    assert!(after.close("a post", day[0].day(), &sums_before).unwrap().is_some());
    let sums_after = sums(&after);
    assert_eq!(after.close("a post", day[0].day(), &sums_after), Ok(None));
    assert_eq!(after.table().unwrap(), table);
    after.keep("a post", &[wrong], now).unwrap();
    let alarms = fs::read_to_string(folder.join("alarms.txt")).unwrap();
    assert_eq!(alarms.lines().count(), 1);
}

/// One more reading, and the day has to be closed again.
#[test]
fn derived_a_reading_that_comes_after_the_evening_opens_the_day() {
    let network = network();
    let north = network.office.friend(NORTH).unwrap();
    let day = day_of(1..=2);
    network.send(&north, &day[1..]);
    network.close(&north, &day[1..]);
    assert!(network.table().unwrap().ends_with("closed"));
    network.send(&north, &day[..1]);
    assert!(network.table().unwrap().ends_with("OPEN"));
    network.close(&north, &day);
    assert!(network.table().unwrap().ends_with("closed"));
}

#[test]
fn derived_forty_posts_at_once_to_the_watt_hour() {
    let network = network();
    let posts: Vec<_> = (1..=40_u64)
        .map(|number| (number, network.office.friend(&format!("p-{number:02}")).unwrap()))
        .collect();
    thread::scope(|scope| {
        for (number, post) in &posts {
            let network = &network;
            scope.spawn(move || {
                let day = day_of(number * 100..=number * 100 + 4);
                // Everything twice, in two calls.
                network.send(post, &day[..300]);
                assert_eq!(network.send(post, &day), "180 new, 300 known");
                assert!(network.close(post, &day).starts_with("closed"));
            });
        }
    });
    let table = network.table().unwrap();
    let energy = |meter: u64| 95 * (30 + meter % 40) + 95 * 95 % 7;
    for ((number, _), line) in posts.iter().zip(table.lines()) {
        let wh: u64 = (number * 100..=number * 100 + 4).map(energy).sum();
        let kwh = format!("{}.{:03}", wh / 1_000, wh % 1_000);
        assert_eq!(line, format!("p-{number:02}  480 readings  5 meters  {kwh} kWh  closed"));
    }
    assert_eq!(table.lines().count(), 40);
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
