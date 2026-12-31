use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::io::Cursor;

use bitcoin2050_zstd::CompressionLevel;
use bitcoin2050_zstd::seekable::{SeekTableError, Writer, table_refusal_of};
use bitcoin2050_zstd::stream::decode_all;

use super::*;
use hours::time_of;
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

/// A line every ten seconds, for sixty days, each followed by `rest`.
fn log(rest: &str) -> String {
    let mut log = String::new();
    for day in 0..60 {
        for second in (0..86_400).step_by(10) {
            let (month, day) = (1 + day / 28, 1 + day % 28);
            let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
            let time = format!("2026-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z");
            writeln!(log, "{time} {rest}").unwrap();
        }
    }
    log
}

fn packed(log: &str) -> Vec<u8> {
    pack(log.as_bytes(), Vec::new()).unwrap().0
}

fn between(packed: &[u8], from: &str, to: &str) -> (String, usize) {
    let mut log = PackedLog::open(Cursor::new(packed)).unwrap();
    let mut lines = Vec::new();
    log.lines_between(from.as_bytes(), to.as_bytes(), |line| lines.write_all(line)).unwrap();
    (String::from_utf8(lines).unwrap(), log.opened_count())
}

/// What a program that reads every line would find.
fn expected(log: &str, from: &str, to: &str) -> String {
    let mut is_wanted = false;
    log.split_inclusive('\n')
        .filter(|line| {
            if let Some(time) = time_of(line.as_bytes()) {
                is_wanted = from.as_bytes() <= time && time < to.as_bytes();
            }
            is_wanted
        })
        .collect()
}

#[test]
fn passing_an_hour_is_found() {
    let (lines, _) = between(&packed(&log("GET / 200")), "2026-02-14T14:00", "2026-02-14T15:00");
    assert_eq!(lines.lines().count(), 360);
    assert!(lines.starts_with("2026-02-14T14:00:00Z GET / 200\n"));
    assert!(lines.ends_with("2026-02-14T14:59:50Z GET / 200\n"));
}

/// Lines of 700 bytes: 2,000 of them take more than the megabyte of an ordinary part.
#[test]
fn passing_long_lines_are_found_at_every_hour() {
    let log = log(&"a long line of JSON ".repeat(34));
    let packed = packed(&log);
    for hour in 0..48 {
        let time = |hour: u32| format!("2026-01-{:02}T{:02}", 10 + hour / 24, hour % 24);
        let (from, to) = (time(hour), time(hour + 1));
        assert!(between(&packed, &from, &to).0 == expected(&log, &from, &to), "{from}");
    }
}

/// Eight threads of a server write their line when they are done, up to a minute late.
#[test]
fn passing_lines_out_of_order_are_all_found() {
    let ordered = log("GET / 200");
    let ordered_lines: Vec<&str> = ordered.lines().take(40_020).collect();
    let mut lines = ordered_lines.clone();
    for place in (0..39_990).step_by(7) {
        lines.swap(place, place + 6);
    }
    let log = lines.join("\n") + "\n";
    let packed = packed(&log);
    // Where one part ends and the next one starts, a line that came late is the easiest to lose.
    for boundary in (2_000..40_000).step_by(2_000) {
        for place in boundary - 10..boundary + 10 {
            let time = |place: usize| {
                String::from_utf8(time_of(ordered_lines[place].as_bytes()).unwrap().to_vec())
                    .unwrap()
            };
            let (from, to) = (time(place), time(place + 3));
            assert!(between(&packed, &from, &to).0 == expected(&log, &from, &to), "{from}");
        }
    }
}

/// With long lines a part has a megabyte, and far fewer than 2,000 lines: one that came 1,999 lines late made the whole log refused.
#[test]
fn passing_a_line_may_come_two_thousand_lines_late_whatever_its_length() {
    let ordered = log(&"a long line of JSON ".repeat(55));
    let ordered: Vec<&str> = ordered.split_inclusive('\n').take(12_000).collect();
    for (from_place, lines_late) in [(4_000, 1_999), (4_501, 2_000), (2_345, 1_234), (7_777, 5)] {
        let mut lines = ordered.clone();
        let late = lines.remove(from_place);
        lines.insert(from_place + lines_late, late);
        let log = lines.concat();
        let packed = packed(&log);
        let time = |place: usize| str::from_utf8(time_of(ordered[place].as_bytes()).unwrap());
        for before in [0, 1, 300] {
            let (from, to) = (time(from_place - before).unwrap(), time(from_place + 1).unwrap());
            let (found, _) = between(&packed, from, to);
            assert!(found == expected(&log, from, to) && found.contains(late), "{lines_late}");
        }
    }
}

/// Lines of every length, each up to 2,000 lines late: what is found is what a program that reads them all would find.
#[test]
fn derived_no_line_is_lost_wherever_the_parts_are_cut() {
    let mut number = 1_u64;
    let mut draw = |below: usize| {
        number = number.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (number >> 33) as usize % below
    };
    let ordered = log("");
    let mut lines: Vec<(usize, String)> = Vec::new();
    for (place, line) in ordered.lines().take(20_000).enumerate() {
        let lateness = if draw(5) == 0 { draw(1_990) } else { 0 };
        lines.push((place + lateness, format!("{line}{}\n", "x".repeat(draw(4) * draw(1_500)))));
    }
    let times: Vec<String> = lines.iter().map(|(_, line)| line[..20].to_owned()).collect();
    lines.sort_by_key(|(place, _)| *place);
    let log: String = lines.into_iter().map(|(_, line)| line).collect();
    let packed = packed(&log);
    for _ in 0..200 {
        let from = draw(19_000);
        let (from, to) = (&times[from], &times[from + 1 + draw(500)]);
        assert!(between(&packed, from, to).0 == expected(&log, from, to), "{from} {to}");
    }
}

#[test]
fn breaking_a_log_that_cannot_be_searched_is_refused() {
    let words = |log: &str| refusal(pack(log.as_bytes(), Vec::new()));
    let no_date = "127.0.0.1 - - [26/Dec/2026:14:05:09 +0100] \"GET /\"\n";
    assert_eq!(words(no_date), "line 1 has no date, such as 2026-12-26T14:05:09Z");
    let twice = log("GET / 200").repeat(2);
    let start =
        format!("line {} goes back in time, to 2026-01-01T00:00:00Z after ", 60 * 8_640 + 1);
    let refused = words(&twice);
    assert!(refused.starts_with(&start) && refused.ends_with(": sort the log first"), "{refused}");
    // A clock that lost its time for one line.
    let ordered = log("GET / 200");
    let mut lines: Vec<&str> = ordered.lines().take(9_000).collect();
    lines[6_999] = "1970-01-01T00:00:12Z GET / 200";
    let expected = format!(
        "line 7000 goes back in time, to 1970-01-01T00:00:12Z after {}: sort the log first",
        &lines[6_998][..20]
    );
    assert_eq!(words(&(lines.join("\n") + "\n")), expected);
}

/// The week of the GPS begins again, or a battery is dead: for some lines, the recorder says 2099. No line after them has a later time.
#[test]
fn passing_a_clock_that_was_wrong_for_a_moment_costs_nothing() {
    let ordered = log("EGT 512");
    let ordered: Vec<&str> = ordered.split_inclusive('\n').take(30_000).collect();
    let part_count = |packed: &[u8]| PackedLog::open(Cursor::new(packed)).unwrap().part_count();
    let usual_count = part_count(&packed(&ordered.concat()));
    // In the middle of a part, at its first line, at the first line of the log, and for longer and longer.
    for (place, count) in [(1_000, 1), (4_000, 1), (3_999, 3), (0, 1), (0, 700), (10_000, 1_900)] {
        let mut lines = ordered.clone();
        lines[place..place + count].fill("2099-12-31T00:00:00Z EGT 512\n");
        let log = lines.concat();
        let (packed, summary) = pack(log.as_bytes(), Vec::new()).unwrap();
        let expected_ahead: Vec<(u64, String)> = (place..place + count)
            .map(|place| (place as u64 + 1, "2099-12-31T00:00:00Z".to_owned()))
            .collect();
        assert_eq!(summary.ahead, expected_ahead, "{place}");
        assert!(part_count(&packed) + 1 >= usual_count, "{place}: {}", part_count(&packed));

        // Those lines are where they were written, and no other hour lost a line.
        let time = |place: usize| &ordered[place][..20];
        let around = (place.saturating_sub(5), place + count + 5);
        assert!(
            between(&packed, time(around.0), time(around.1)).0
                == lines[around.0..around.1].concat()
        );
        for hour in (0..29_000).step_by(997) {
            let hour_of = |lines: &[&str]| {
                let lines = lines[hour..hour + 360].iter().filter(|line| line.starts_with("2026"));
                lines.copied().collect::<String>()
            };
            let (found, opened) = between(&packed, time(hour), time(hour + 360));
            let found: Vec<&str> = found.split_inclusive('\n').collect();
            let found: String = found.into_iter().filter(|line| line.starts_with("2026")).collect();
            assert!(found == hour_of(&lines) && opened <= 9, "{place} {hour}: {opened}");
        }
        assert!(decode_all(packed.as_slice()).unwrap() == log.into_bytes());
    }
}

/// The recorder starts without its clock for longer than a part: no question gave these lines, that go with the first one whose time is right.
#[test]
fn breaking_a_clock_that_is_wrong_for_the_whole_first_part_hides_no_line() {
    let ordered = log("EGT 512");
    let mut lines: Vec<&str> = ordered.split_inclusive('\n').take(12_000).collect();
    let first_right = &lines[2_500][..20];
    let next_hour = &lines[2_860][..20];
    lines[..2_500].fill("2099-12-31T00:00:00Z EGT 512\n");
    let packed = packed(&lines.concat());
    assert!(between(&packed, first_right, next_hour).0 == lines[..2_860].concat());
    assert_eq!(between(&packed, "2026-01-01", first_right).0, "");
}

/// One line that comes later than it should is not a reason to doubt all those before it.
#[test]
fn neutral_a_line_that_is_very_late_accuses_no_clock() {
    let ordered = log("GET / 200");
    let mut lines: Vec<&str> = ordered.lines().take(12_000).collect();
    let late = lines.remove(3_600);
    lines.insert(6_000, late);
    let (packed, summary) = pack((lines.join("\n") + "\n").as_bytes(), Vec::new()).unwrap();
    assert_eq!(summary.ahead, []);
    let after = &ordered.lines().nth(3_601).unwrap()[..20];
    assert_eq!(between(&packed, &late[..20], after).0, format!("{late}\n"));
}

/// Late lines, lines without a date, and a clock that is wrong now and then, for a while each time: what is found is what a program that reads them all
/// would find, if it were told which dates are wrong.
#[test]
fn derived_wrong_clocks_and_late_lines_lose_nothing() {
    let mut number = 7_u64;
    let mut draw = |below: usize| {
        number = number.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (number >> 33) as usize % below
    };
    let ordered = log("");
    let mut lines: Vec<(usize, String)> = Vec::new();
    for (place, line) in ordered.lines().take(40_000).enumerate() {
        let lateness = if draw(5) == 0 { draw(1_400) } else { 0 };
        let trace = if draw(4) == 0 { "    at main\n" } else { "" };
        lines.push((place + lateness, format!("{line}{}\n{trace}", "x".repeat(draw(200)))));
    }
    lines.sort_by_key(|(place, _)| *place);
    let mut lines: Vec<String> = lines.into_iter().map(|(_, line)| line).collect();
    let times: Vec<String> = lines.iter().map(|line| line[..20].to_owned()).collect();
    for _ in 0..12 {
        let start = draw(39_000);
        let year = ["2099", "2027"][draw(2)];
        for line in &mut lines[start..start + 1 + draw(600)] {
            line.replace_range(..4, year);
        }
    }
    let log = lines.concat();
    let (packed, summary) = pack(log.as_bytes(), Vec::new()).unwrap();
    assert!(summary.ahead.len() > 1_000, "{}", summary.ahead.len());
    let ahead: HashSet<u64> = summary.ahead.iter().map(|(number, _)| *number).collect();
    // A date that is told to be wrong is hidden from the program that reads every line.
    let numbered = log.split_inclusive('\n').zip(1..);
    let told: String = numbered
        .map(
            |(line, number)| {
                if ahead.contains(&number) { format!("?{line}") } else { line.to_owned() }
            },
        )
        .collect();
    for _ in 0..300 {
        let (one, other) = (&times[draw(times.len())], &times[draw(times.len())]);
        let (from, to) = if one < other { (one, other) } else { (other, one) };
        if from == to {
            continue;
        }
        let found = between(&packed, from, to).0;
        assert!(found == expected(&told, from, to).replace('?', ""), "{from} {to}");
    }
}

/// Nothing says yet that those after it are right.
#[test]
fn neutral_a_wrong_clock_at_the_end_of_the_log_is_found_at_the_time_that_it_says() {
    let ordered = log("GET / 200");
    let mut lines: Vec<&str> = ordered.lines().take(10_000).collect();
    lines[9_500] = "2099-12-31T00:00:00Z GET / 500";
    let (packed, summary) = pack((lines.join("\n") + "\n").as_bytes(), Vec::new()).unwrap();
    assert_eq!(summary.ahead, []);
    assert_eq!(between(&packed, "2099", "2100").0, "2099-12-31T00:00:00Z GET / 500\n");
}

/// The date and the hour of most servers are two words: the log was taken, and no hour could be asked of it.
#[test]
fn passing_an_hour_after_a_space_is_found_too() {
    let log = log("INFO GET / 200").replace('T', " ").replace('Z', ",123");
    let packed = packed(&log);
    let (from, to) = ("2026-02-14 14", "2026-02-14 15");
    let (lines, _) = between(&packed, from, to);
    assert!(lines.lines().count() == 360 && lines == expected(&log, from, to));
    assert_eq!(
        time_of(b"2026-02-14 14:05:09,123 INFO"),
        Some(b"2026-02-14 14:05:09,123".as_slice())
    );
    assert_eq!(time_of(b"2026-02-14 14 users"), Some(b"2026-02-14".as_slice()));
    let mut log = PackedLog::open(Cursor::new(packed)).unwrap();
    let error = refusal(log.lines_between(b"2026-02-14T14", b"2026-02-14T15", |_| Ok(())));
    let model = "2026-01-01 00:00:00,123";
    assert_eq!(
        error,
        format!("2026-02-14T14: write it as this log does, {model}, or its start, as 2026-01")
    );
}

#[test]
fn breaking_a_file_without_its_table_is_refused() {
    let mut cut = packed(&log("GET / 200"));
    cut.pop();
    let error = PackedLog::open(Cursor::new(cut)).err().unwrap();
    assert!(matches!(table_refusal_of(&error), Some(SeekTableError::NoTable)), "{error}");
}

/// Any program may make a file with such a table. It cuts the lines where it likes, and the answer was empty, without an error.
#[test]
fn breaking_a_file_cut_by_another_program_is_refused() {
    let mut writer = Writer::new(Vec::new(), CompressionLevel::DEFAULT);
    writer.write_all(log("GET / 200").as_bytes()).unwrap();
    let mut log = PackedLog::open(Cursor::new(writer.finish().unwrap())).unwrap();
    let error = refusal(log.lines_between(b"2026-02-14", b"2026-02-15", |_| Ok(())));
    assert_eq!(error, "a part does not start with a date: `pack` makes ours");
}

/// Nobody came for a year.
#[test]
fn neutral_an_empty_log_gives_nothing() {
    assert_eq!(between(&packed(""), "2026", "2027").0, "");
}

#[test]
fn breaking_a_damaged_file_is_named() {
    let folder = TestFolder::new("hours-damaged");
    let mut packed = packed(&log("GET / 200"));
    let first_part = packed.len() / 260 / 2;
    packed[first_part] ^= 1;
    let year = folder.write("year.zst", &packed);
    let error = refusal(show(&year, b"2026-01-01", b"2026-01-02"));
    assert!(error.starts_with(&format!("{}: ", year.display())), "{error}");
}

#[test]
fn neutral_an_hour_without_a_line_gives_nothing() {
    let packed = packed(&log("GET / 200"));
    for (from, to) in [
        ("2027-01-01", "2028-01-01"),
        ("2020-01-01", "2021-01-01"),
        ("2026-02-14T14:00:01", "2026-02-14T14:00:09"),
    ] {
        assert_eq!(between(&packed, from, to).0, "", "{from}");
    }
}

/// A stack trace has no date: it comes with the line before it, and with no other hour.
#[test]
fn neutral_lines_without_a_date_follow_their_entry() {
    let log = log("ERROR\n    at pay (shop.js:12)\n    at main");
    let (from, to) = ("2026-02-14T14", "2026-02-14T15");
    let (lines, _) = between(&packed(&log), from, to);
    assert_eq!(lines.lines().count(), 3 * 360);
    assert!(lines == expected(&log, from, to));
}

#[test]
fn inverse_the_whole_time_gives_the_log_back() {
    let log = log("GET / 200");
    let packed = packed(&log);
    assert!(between(&packed, "2000-01-01", "2100-01-01").0 == log);
    // The `zstd` program opens it as any other file.
    assert!(decode_all(packed.as_slice()).unwrap() == log.into_bytes());
}

/// "3 parts out of 1 were opened": each was counted as many times as it was looked at.
#[test]
fn derived_no_more_parts_are_opened_than_there_are() {
    let small: String = log("GET / 200").split_inclusive('\n').take(30).collect();
    for (from, to) in [("2026", "2027"), ("2026-01-01", "2026-01-02"), ("2030", "2031")] {
        assert_eq!(between(&packed(&small), from, to).1, 1);
    }
}

#[test]
fn derived_few_parts_are_opened() {
    let packed = packed(&log("GET / 200"));
    assert_eq!(PackedLog::open(Cursor::new(&packed)).unwrap().part_count(), 260);
    let (_, opened) = between(&packed, "2026-02-14T14:00", "2026-02-14T15:00");
    assert!(opened <= 12, "{opened}");
}

#[test]
fn derived_a_wrong_name_leaves_no_file() {
    let folder = TestFolder::new("hours-derived");
    let (absent, packed) = (folder.join("absent.log"), folder.join("year.zst"));
    let error = refusal(pack_file(&absent, &packed));
    assert!(error.starts_with(&format!("{}: ", absent.display())), "{error}");
    fs::write(&absent, "no date").unwrap();
    refusal(pack_file(&absent, &packed));
    assert_eq!(folder.names(), ["absent.log"]);
}

/// The page says that a month is `2026-07 2026-08`, and the program refused it.
#[test]
fn passing_both_ends_are_as_short_as_you_like() {
    let log = log("GET / 200");
    let packed = packed(&log);
    for (from, to) in [("2026", "2027"), ("2026-02", "2026-03"), ("2026-01-28", "2026-02-01T05")] {
        let (lines, _) = between(&packed, from, to);
        assert!(!lines.is_empty() && lines == expected(&log, from, to), "{from}");
    }
}

/// `2026-7` comes after all the months of 2026: the answer was empty, as if nobody had come in July.
#[test]
fn breaking_what_is_not_the_start_of_a_time_is_refused() {
    let folder = TestFolder::new("hours-times");
    let year = folder.write("year.zst", &packed(&log("GET / 200")));
    let show = |from: &str, to: &str| refusal(show(&year, from.as_bytes(), to.as_bytes()));
    let place = year.display();
    for wrong in [
        "14h",
        "202",
        "2026/07",
        "2026-7",
        "2026-13",
        "2026-02-0",
        "2026-02-32",
        "2026-07-14T1",
        "2026-07-14T25",
        "2026-07-14t10",
        // With a space, it would come before every hour of the day, and give the wrong lines.
        "2026-07-14 10",
        "2026-07-14T10:05:09Z and more",
    ] {
        let as_it_is = "write it as this log does, 2026-01-01T00:00:00Z, or its start, as 2026-01";
        assert_eq!(show(wrong, "2027"), format!("{place}: {wrong}: {as_it_is}"));
        assert_eq!(show("2026", wrong), format!("{place}: {wrong}: {as_it_is}"));
    }
    let order = "is not after 2026-07-14T11: give the start, then the end";
    assert_eq!(show("2026-07-14T11", "2026-07-14T10"), format!("{place}: 2026-07-14T10 {order}"));
    assert_eq!(show("2026-07-14T11", "2026-07-14T11"), format!("{place}: 2026-07-14T11 {order}"));
    let error = refusal(super::show(Path::new("no such log"), b"2026-07", b"2026-08"));
    assert!(error.starts_with("no such log: "), "{error}");
}

/// A log of days alone, and one with another sign between the day and the hour.
#[test]
fn neutral_a_log_that_writes_the_time_in_its_own_way_is_asked_in_the_same_way() {
    let days = "2026-02-14 GET / 200\n2026-02-15 GET / 200\n";
    assert_eq!(between(&packed(days), "2026-02-14", "2026-02-15").0, "2026-02-14 GET / 200\n");
    let mut log = PackedLog::open(Cursor::new(packed(days))).unwrap();
    let error = refusal(log.lines_between(b"2026-02-14T10", b"2026-02-14T11", |_| Ok(())));
    assert!(error.starts_with("2026-02-14T10: write it as this log does, 2026-02-14, "), "{error}");
    let other = "2026-02-14_10:05:09 GET / 200\n";
    assert_eq!(between(&packed(other), "2026-02-14_10", "2026-02-14_11").0, other);
}
