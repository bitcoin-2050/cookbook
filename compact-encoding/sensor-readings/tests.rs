use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use super::csv::reading_of;
use super::readings::Added;
use super::test_folder::TestFolder;
use super::*;

const READINGS_PER_DAY: usize = 5 * 24 * 60;

fn file_in(folder: &TestFolder) -> PathBuf {
    folder.0.join("house.readings")
}

/// What can be read, and how many holes there are.
fn all_in(file: &Path) -> (Vec<Reading>, usize) {
    let mut readings = Vec::new();
    let missing = read(file, |reading| readings.push(reading)).unwrap();
    (readings, missing.holes.len())
}

fn week() -> Vec<Reading> {
    example_week().collect()
}

fn reading(time_seconds: i64, sensor: &str, hundredths: i64) -> Reading {
    Reading { time_seconds, sensor: sensor.to_owned(), hundredths }
}

/// Where each block of the file starts, and its end.
fn starts_in(bytes: &[u8]) -> Vec<usize> {
    let mut starts = vec![8];
    while starts[starts.len() - 1] < bytes.len() {
        let start = starts[starts.len() - 1];
        let length = u32::from_le_bytes(*bytes[start..].first_chunk().unwrap());
        starts.push(start + 8 + length as usize);
    }
    starts
}

/// A file where each day was added alone, and where the readings of each of them start: an opening comes before.
fn five_days(folder: &TestFolder) -> (Vec<Vec<Reading>>, Vec<Range<usize>>) {
    let days: Vec<Vec<Reading>> =
        week().chunks(READINGS_PER_DAY).take(5).map(<[Reading]>::to_vec).collect();
    for day in &days {
        add(&file_in(folder), day).unwrap();
    }
    let starts = starts_in(&fs::read(file_in(folder)).unwrap());
    let places = starts[1..].windows(2).step_by(2).map(|place| place[0]..place[1]).collect();
    (days, places)
}

/// What is shown of a time without any reading.
fn silent(from: i64, to: i64) -> Shown {
    Shown { lines: String::new(), silences: vec![(from, to)], missing: None }
}

/// What is said of an `add` that is not whole, for the readings of the example.
fn told_again(path: &str, readings: &[Reading]) -> String {
    let (first, last) = (readings[0].time_seconds, readings[readings.len() - 1].time_seconds);
    let count = readings.len();
    format!(
        "{path}: an add was cut or damaged, add its CSV again: {count} readings from {first} to {last}, \
         attic, bedroom, cellar, garden, kitchen"
    )
}

#[test]
fn passing_a_week_added_day_by_day_comes_back() {
    let folder = TestFolder::new("passing");
    let mut bytes = 0;
    for day in week().chunks(READINGS_PER_DAY) {
        bytes += add(&file_in(&folder), day).unwrap().bytes;
    }
    assert!(all_in(&file_in(&folder)) == (week(), 0));
    assert!(bytes < week().len() as u64, "less than a byte for each reading: {bytes}");
}

#[test]
fn breaking_another_file_is_refused_and_left_alone() {
    let folder = TestFolder::new("another");
    fs::write(file_in(&folder), b"time,sensor,value\n").unwrap();
    let error = add(&file_in(&folder), &week()).unwrap_err().to_string();
    assert_eq!(error, "this is not a file of readings");
    assert_eq!(fs::read(file_in(&folder)).unwrap(), b"time,sensor,value\n");
}

/// Any bit of the second day, its length included: that day is lost and told, and the four others are read.
#[test]
fn breaking_a_changed_bit_costs_one_day_and_is_told() {
    let folder = TestFolder::new("bit");
    let (days, places) = five_days(&folder);
    let whole = fs::read(file_in(&folder)).unwrap();
    let others = [&days[0][..], &days[2], &days[3], &days[4]].concat();
    let Range { start, end } = places[1];
    for position in (start..start + 8).chain((start + 8..end).step_by(211)) {
        let mut damaged = whole.clone();
        damaged[position] ^= 1 << (position % 8);
        fs::write(file_in(&folder), damaged).unwrap();
        assert!(all_in(&file_in(&folder)) == (others.clone(), 1), "byte {position}");
        let path = file_in(&folder).to_string_lossy().into_owned();
        let shown = readings_of(&path, "garden", 0..i64::MAX).unwrap();
        assert_eq!(shown.lines.lines().count(), 4 * READINGS_PER_DAY / 5);
        let expected = told_again(&path, &days[1]).replacen(
            "an add",
            &format!("bytes {start} to {end} cannot be read\nan add"),
            1,
        );
        assert_eq!(shown.missing, Some(expected), "byte {position}");
    }
}

/// The first eight bytes say what the file is. One of them damaged, or all, hides no reading, and more can be added.
#[test]
fn breaking_a_damage_in_the_first_bytes_costs_no_reading_and_is_told() {
    let folder = TestFolder::new("damaged-mark");
    let (days, places) = five_days(&folder);
    let whole = fs::read(file_in(&folder)).unwrap();
    let one_byte = (0..8).map(|position| position..position + 1);
    for damage in one_byte.chain(std::iter::once(0..8)) {
        let mut damaged = whole.clone();
        damaged[damage.clone()].iter_mut().for_each(|byte| *byte ^= 0xff);
        fs::write(file_in(&folder), &damaged).unwrap();
        assert!(all_in(&file_in(&folder)) == (days.concat(), 1), "bytes {damage:?}");
        let path = file_in(&folder).to_string_lossy().into_owned();
        let expected = format!("{path}: bytes 0 to 8 cannot be read");
        assert_eq!(readings_of(&path, "attic", 0..1).unwrap().missing, Some(expected));
        assert_eq!(
            add(&file_in(&folder), &days[0]).unwrap().missing.holes,
            [Range { start: 0, end: 8 }]
        );
        assert!(fs::read(file_in(&folder)).unwrap().starts_with(&damaged));
    }
    // A sector of the disk takes the first day with it.
    let mut damaged = whole.clone();
    damaged[..places[0].start + 512].fill(0);
    fs::write(file_in(&folder), &damaged).unwrap();
    assert!(all_in(&file_in(&folder)).0 == days[1..].concat());
}

/// The first block of an `add` holds no reading: they are all shown, and the damage is told all the same.
#[test]
fn neutral_a_damage_before_the_readings_costs_none() {
    let folder = TestFolder::new("opening");
    let (days, places) = five_days(&folder);
    let mut damaged = fs::read(file_in(&folder)).unwrap();
    let (start, end) = (places[0].end, places[1].start);
    damaged[start + 20] ^= 1;
    fs::write(file_in(&folder), &damaged).unwrap();
    assert!(all_in(&file_in(&folder)) == (days.concat(), 1));
    let path = file_in(&folder).to_string_lossy().into_owned();
    let expected = format!("{path}: bytes {start} to {end} cannot be read");
    assert_eq!(readings_of(&path, "attic", 0..1).unwrap().missing, Some(expected));
}

/// After a damaged length, eight bytes that look like another one, and that would take the rest of the file with them.
#[test]
fn breaking_bytes_that_look_like_a_length_hide_nothing() {
    let folder = TestFolder::new("look");
    let (days, places) = five_days(&folder);
    let start = places[1].start;
    let mut damaged = fs::read(file_in(&folder)).unwrap();
    damaged[start] ^= 1;
    let to_the_end = u32::try_from(damaged.len() - start - 100 - 8).unwrap();
    let false_header = [to_the_end.to_le_bytes(), (!to_the_end).to_le_bytes()].concat();
    damaged[start + 100..start + 108].copy_from_slice(&false_header);
    fs::write(file_in(&folder), &damaged).unwrap();
    let others = [&days[0][..], &days[2], &days[3], &days[4]].concat();
    assert!(all_in(&file_in(&folder)) == (others, 1));
}

/// Nothing goes away because of a damage before it.
#[test]
fn breaking_an_add_after_a_damage_moves_nothing() {
    let folder = TestFolder::new("after");
    let (days, places) = five_days(&folder);
    let mut damaged = fs::read(file_in(&folder)).unwrap();
    damaged[places[1].start + 2] ^= 1;
    fs::write(file_in(&folder), &damaged).unwrap();
    let added = add(&file_in(&folder), &days[1]).unwrap();
    assert_eq!(added.aside, None);
    assert!(fs::read(file_in(&folder)).unwrap().starts_with(&damaged));
    let expected = [&days[0][..], &days[2], &days[3], &days[4], &days[1]].concat();
    assert!(all_in(&file_in(&folder)) == (expected, 1));
}

/// Wherever the power went off, the first day is there, and the next `add` works. What each cut left has a file of its own.
#[test]
fn neutral_a_cut_costs_nothing_of_what_was_there() {
    let folder = TestFolder::new("neutral");
    let (first, second) = (&week()[..500], &week()[500..900]);
    add(&file_in(&folder), first).unwrap();
    add(&file_in(&folder), second).unwrap();
    let both = fs::read(file_in(&folder)).unwrap();
    let starts: Vec<u64> = starts_in(&both).into_iter().map(|start| start as u64).collect();
    // In the first block of the second `add`, that says what it was given, then in its readings.
    let cuts = [(2, 1), (2, 4), (2, 8), (2, 40), (3, 1), (3, 90)];
    for (number, (block, left)) in (1..).zip(cuts) {
        let size = starts[block] + left;
        fs::write(file_in(&folder), &both[..usize::try_from(size).unwrap()]).unwrap();
        assert!(all_in(&file_in(&folder)) == (first.to_vec(), 1), "cut at {size}");
        let Added { aside, .. } = add(&file_in(&folder), second).unwrap();
        assert!(all_in(&file_in(&folder)) == (week()[..900].to_vec(), 0), "cut at {size}");
        // In its first block, an `add` has not yet said what it was given.
        let (word, number) = if block == 2 { ("lost", number) } else { ("cut", number - 4) };
        let expected = folder.0.join(format!("house.readings.{word}-{number}"));
        assert_eq!(aside.as_deref(), Some(expected.as_path()));
        assert_eq!(fs::metadata(expected).unwrap().len(), left);
    }
}

/// The power goes off just between two blocks of an `add`, and the file looks whole. It is told at each `show`, whatever is added after, until
/// the same readings come again: an inspector who reads three years later must not see a hole that nobody speaks of.
#[test]
fn breaking_an_add_that_was_cut_is_told_until_it_comes_again() {
    let folder = TestFolder::new("between");
    let path = file_in(&folder).to_string_lossy().into_owned();
    let (before, long, after) = (&week()[..500], &week()[500..25_500], &week()[25_500..30_000]);
    add(&file_in(&folder), before).unwrap();
    add(&file_in(&folder), long).unwrap();
    let whole = fs::read(file_in(&folder)).unwrap();
    let starts = starts_in(&whole);
    assert_eq!(starts.len(), 7); // two blocks, then four, and the end
    // Between two blocks, or in the middle of one.
    for end in [starts[3], starts[3] + 60, starts[4], starts[5], starts[5] + 1] {
        fs::write(file_in(&folder), &whole[..end]).unwrap();
        assert!(readings_of(&path, "attic", 0..i64::MAX).unwrap().missing.is_some());
        for _night in 0..2 {
            let added = add(&file_in(&folder), after).unwrap();
            assert_eq!(added.missing.not_whole.len(), 1, "cut at {end}");
            let missing = readings_of(&path, "attic", 0..i64::MAX).unwrap().missing;
            assert_eq!(missing, Some(told_again(&path, long)), "cut at {end}");
        }
        assert!(add(&file_in(&folder), long).unwrap().missing.is_nothing());
        let shown = readings_of(&path, "attic", 0..i64::MAX).unwrap();
        assert_eq!((shown.lines.lines().count(), shown.missing), (30_000 / 5, None));
    }
    // The end of the first `add`, before the second one: nothing is missing.
    fs::write(file_in(&folder), &whole[..starts[2]]).unwrap();
    assert!(add(&file_in(&folder), long).unwrap().missing.is_nothing());
}

/// Cut in its very first bytes, an `add` has said nothing of what it was given. Whoever adds its CSV again says so, by removing what is left.
#[test]
fn breaking_an_add_cut_before_it_said_anything_is_told_too() {
    let folder = TestFolder::new("lost");
    let path = file_in(&folder).to_string_lossy().into_owned();
    let missing = || readings_of(&path, "attic", 0..1).unwrap().missing;
    let told = |number: usize| {
        let words =
            "an add was cut before it said what it was given: add its CSV again, then remove";
        format!("{words} {path}.lost-{number}")
    };
    // In the mark of the file, then in the first block of the next `add`.
    fs::write(&path, b"read").unwrap();
    add(&file_in(&folder), &week()[..500]).unwrap();
    assert_eq!(missing(), Some(format!("{path}: {}", told(1))));
    let end = fs::metadata(&path).unwrap().len();
    add(&file_in(&folder), &week()[500..900]).unwrap();
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(end + 5).unwrap();
    let added = add(&file_in(&folder), &week()[500..900]).unwrap();
    assert_eq!(added.missing.lost.len(), 2);
    assert_eq!(missing(), Some(format!("{path}: {}\n{}", told(1), told(2))));
    for number in [1, 2] {
        fs::remove_file(format!("{path}.lost-{number}")).unwrap();
    }
    assert_eq!(missing(), None);
}

/// A lock that is a link would make a file where somebody else wants one, `/etc/nologin` for example.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_a_file_is_not_followed() {
    let folder = TestFolder::new("link");
    for name in ["house.readings.lock", "house.readings"] {
        let ours = folder.0.join(name);
        std::os::unix::fs::symlink("elsewhere", &ours).unwrap();
        let refusal = add(&file_in(&folder), &week()[..5]).unwrap_err().to_string();
        assert_eq!(refusal, "a link is in the place of this file");
        assert!(!folder.0.join("elsewhere").exists());
        fs::remove_file(ours).unwrap();
    }
}

/// The box was off when a day should have been added: the file is whole, and has a day less.
#[test]
fn derived_a_time_without_any_reading_is_told() {
    let minutes = |range: Range<i64>| range.map(|minute| minute * 60);
    let two_days: Vec<i64> = minutes(0..1_440).chain(minutes(2_880..4_320)).collect();
    assert_eq!(silences_in(&two_days), [(1_439 * 60, 2_880 * 60)]);
    // A radio that loses some readings in a row is no silence.
    let some_lost: Vec<i64> = minutes(0..100).chain(minutes(109..200)).collect();
    for times in [&some_lost[..], &[], &[5], &[5, i64::MAX], &[i64::MIN, 0, i64::MAX]] {
        assert_eq!(silences_in(times), []);
    }
}

/// What a spreadsheet or a recorder writes: a line of titles, the mark of Excel, the end of lines of Windows, an empty line at the end.
#[test]
fn neutral_the_titles_of_a_csv_and_its_empty_lines_are_nothing() {
    let plain = read_csv(&b"60,garden,1.5\n120,garden,2\n"[..]).unwrap();
    for text in [
        "time,sensor,value\n60,garden,1.5\n120,garden,2\n",
        "\u{feff}60,garden,1.5\r\n120,garden,2\r\n\r\n",
        "\u{feff}\"Time (1970)\",\"Sensor\",\"\u{b0}C\"\n60,garden,1.5\n\n120,garden,2\n",
    ] {
        assert_eq!(read_csv(text.as_bytes()).unwrap(), plain, "{text:?}");
    }
}

#[test]
fn breaking_a_line_that_is_no_reading_is_shown_with_its_number() {
    let refusal = |text: &str| read_csv(text.as_bytes()).unwrap_err().to_string();
    let not_like = |number: usize, line: &str| {
        format!("line {number}: {line:?} is not like 1767225600,garden,-2.35")
    };
    // A first line that was damaged is no line of titles.
    for line in ["x60,garden,1.5", "60,garden,x", "60;garden;1.5", "\u{a0}60,garden,1.5"] {
        assert_eq!(refusal(line), not_like(1, line));
    }
    assert_eq!(refusal("60,garden,1\ntime,sensor,value\n"), not_like(2, "time,sensor,value"));
    for empty in ["", "\n", "time,sensor,value\n"] {
        assert_eq!(refusal(empty), "there is no reading in it");
    }
    // The recorder was still writing: -18.42 would be kept as -1.
    let cut = refusal("60,garden,-18.40\n120,garden,-1");
    assert_eq!(
        cut,
        "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line"
    );
}

/// A large `add` takes some time: whoever read in the middle of it found a file that looked cut.
#[test]
fn neutral_who_reads_waits_for_who_adds() {
    let folder = TestFolder::new("waits");
    let file = file_in(&folder);
    add(&file, &week()[..500]).unwrap();
    let lock = folder.0.join("house.readings.lock");
    let turn = fs::File::open(&lock).unwrap();
    turn.lock().unwrap();
    let read_by = file.clone();
    let reader = thread::spawn(move || all_in(&read_by).0.len());
    thread::sleep(Duration::from_millis(200));
    assert!(!reader.is_finished());
    turn.unlock().unwrap();
    assert_eq!(reader.join().unwrap(), 500);
    // Without the lock, it is a copy: nobody adds to it.
    fs::remove_file(lock).unwrap();
    assert_eq!(all_in(&file).0.len(), 500);
}

/// A second value for the same minute took the place of the first one, without a word. The inspector sees both, the later one after.
#[test]
fn derived_a_value_that_was_corrected_is_shown_after_the_first_one() {
    let folder = TestFolder::new("corrected");
    let path = file_in(&folder).to_string_lossy().into_owned();
    let shown = || readings_of(&path, "garden", 0..61).unwrap();
    let (first, corrected) = (reading(60, "garden", 481), reading(60, "garden", 1481));
    for (each, expected) in [
        (&first, "60,garden,4.81\n"),
        (&corrected, "60,garden,4.81\n60,garden,14.81\n"),
        (&corrected, "60,garden,4.81\n60,garden,14.81\n"),
        (&first, "60,garden,14.81\n60,garden,4.81\n"),
    ] {
        add(&file_in(&folder), std::slice::from_ref(each)).unwrap();
        assert_eq!((shown().lines, shown().missing), (expected.to_owned(), None));
    }
    // The second time is the first one that is not shown.
    assert_eq!(readings_of(&path, "garden", 0..60).unwrap(), silent(0, 60));
}

#[test]
fn inverse_a_line_written_from_a_reading_gives_it_back() {
    let far = i64::MAX / 100 * 100;
    for each in [reading(0, "a", 0), reading(-5, "b", -7), reading(i64::MIN, "", far)] {
        assert_eq!(reading_of(line_of(&each).trim_end()), Some(each));
    }
    assert_eq!(reading_of("60,garden,-2.3"), Some(reading(60, "garden", -230)));
    for bad in ["", "60,garden", "60,garden,", "60,garden,2.345", "60,garden,2,3", "x,garden,2"] {
        assert_eq!(reading_of(bad), None, "{bad}");
    }
}

/// The power went off during the very first `add`.
#[test]
fn neutral_a_file_cut_in_its_first_bytes_begins_again() {
    let folder = TestFolder::new("first-bytes");
    for size in 0..8 {
        fs::write(file_in(&folder), &b"readings"[..size]).unwrap();
        add(&file_in(&folder), &week()[..500]).unwrap();
        assert!(all_in(&file_in(&folder)) == (week()[..500].to_vec(), 0), "cut at {size}");
    }
}

/// The same CSV, added twice by mistake.
#[test]
fn neutral_what_was_added_twice_is_shown_once() {
    let folder = TestFolder::new("twice");
    let path = file_in(&folder).to_string_lossy().into_owned();
    add(&file_in(&folder), &week()[..500]).unwrap();
    let once = readings_of(&path, "attic", 0..i64::MAX).unwrap();
    add(&file_in(&folder), &week()[..500]).unwrap();
    assert_eq!(readings_of(&path, "attic", 0..i64::MAX).unwrap(), once);
}

/// It showed nothing and ended well, as for a sensor that was silent.
#[test]
fn breaking_a_sensor_that_nobody_knows_is_told() {
    let folder = TestFolder::new("unknown");
    let path = file_in(&folder).to_string_lossy().into_owned();
    add(&file_in(&folder), &week()[..500]).unwrap();
    let error = readings_of(&path, "gadren", 0..i64::MAX).unwrap_err().to_string();
    let expected = "no sensor is called gadren. There are: attic, bedroom, cellar, garden, kitchen";
    assert_eq!(error, expected);
    // This one is known, and said nothing in that time.
    assert_eq!(readings_of(&path, "garden", 0..60).unwrap(), silent(0, 60));
}

/// Times that go back, values at both ends, a sensor that comes late.
#[test]
fn derived_no_order_is_asked_of_the_readings() {
    let folder = TestFolder::new("derived");
    let readings = vec![
        reading(i64::MAX, "one", i64::MIN),
        reading(i64::MIN, "one", i64::MAX),
        reading(0, "two", -1),
        reading(0, "one", 1),
    ];
    add(&file_in(&folder), &readings).unwrap();
    assert_eq!(all_in(&file_in(&folder)), (readings, 0));
}

/// "Give me March": the thermometer stopped on the 7th, or a whole month has no reading. The seven days came, or nothing at all, without a word.
#[test]
fn breaking_a_silence_at_either_end_of_what_was_asked_for_is_told() {
    const DAY: i64 = 86_400;
    let folder = TestFolder::new("ends");
    let path = file_in(&folder).to_string_lossy().into_owned();
    add(&file_in(&folder), &week()).unwrap();
    let start = week()[0].time_seconds;
    let last = start + 7 * DAY - 60;
    let silences = |wanted: Range<i64>| readings_of(&path, "garden", wanted).unwrap().silences;
    assert_eq!(silences(start..start + 7 * DAY), []);
    assert_eq!(silences(start..start + 31 * DAY), [(last, start + 31 * DAY)]);
    assert_eq!(silences(start - DAY..start + DAY), [(start - DAY, start)]);
    assert_eq!(silences(start + DAY..start + 2 * DAY + 300), []);
    let after = (start + 31 * DAY, start + 59 * DAY);
    assert_eq!(silences(after.0..after.1), [after]);
    let refusal = show(&path, "garden", after.0, after.1).unwrap_err().to_string();
    assert_eq!(refusal, "there is no reading to show");
}

/// Ten thousand of the longest names that there are, then the balance of 700,000 accounts: `add` said that all of these was written, and then `show`
/// named for ever a part of the file that cannot be read.
#[test]
fn derived_what_an_add_has_taken_is_read_back_however_many_names_there_are() {
    let folder = TestFolder::new("names");
    let long_names = |number: i64| reading(number, &format!("{number:01000}"), number);
    let accounts = |number: i64| reading(60, &format!("account-{number:020}"), number);
    let mut expected: Vec<Reading> = (0..10_000).map(long_names).collect();
    add(&file_in(&folder), &expected).unwrap();
    assert!(all_in(&file_in(&folder)) == (expected.clone(), 0));

    let second: Vec<Reading> = (0..700_000).map(accounts).collect();
    let added = add(&file_in(&folder), &second).unwrap();
    assert!(added.missing.is_nothing());
    expected.extend(second);
    assert!(all_in(&file_in(&folder)) == (expected, 0));
}

/// The power goes off during an `add` of 30,000 accounts: what is told fits on a screen, and goes away once they are added again.
#[test]
fn breaking_an_add_of_many_sensors_that_was_cut_is_told_in_a_few_words() {
    let folder = TestFolder::new("many");
    let path = file_in(&folder).to_string_lossy().into_owned();
    let readings: Vec<Reading> =
        (0..30_000).map(|number| reading(60, &format!("{number:05}"), number)).collect();
    add(&file_in(&folder), &readings).unwrap();
    let starts = starts_in(&fs::read(file_in(&folder)).unwrap());
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_len(starts[2] as u64).unwrap();
    let missing = || readings_of(&path, "00000", 0..61).unwrap().missing;
    let expected = format!(
        "{path}: an add was cut or damaged, add its CSV again: 30000 readings from 60 to 60, \
         00000, 00001, 00002, 00003, 00004, 00005, 00006, 00007, 00008, 00009 and 29990 others"
    );
    assert_eq!(missing(), Some(expected));
    let refusal = readings_of(&path, "x", 0..61).unwrap();
    assert!(refusal.missing.is_some());
    add(&file_in(&folder), &readings).unwrap();
    assert_eq!(missing(), None);
    let refusal = readings_of(&path, "x", 0..61).unwrap_err().to_string();
    assert_eq!(
        refusal,
        "no sensor is called x. There are: 00000, 00001, 00002, 00003, 00004, 00005, 00006, 00007, 00008, 00009 and 29990 others"
    );
}

/// An `add` of one reading said `1 readings`.
#[test]
fn neutral_one_reading_is_one() {
    let numbers = [0, 1, 2].map(|count| counted(count, "reading"));
    assert_eq!(numbers, ["0 readings", "1 reading", "2 readings"]);
}

/// The verb goes with its number: a message was lost, and two were.
#[test]
fn derived_a_verb_goes_with_its_number() {
    let lost = [0, 1, 2]
        .map(|count| counted::one_or_many(count, "message was lost", "messages were lost"));
    assert_eq!(lost, ["0 messages were lost", "1 message was lost", "2 messages were lost"]);
}

/// A line without its end of name, for example: nothing of its CSV is added.
#[test]
fn breaking_a_name_that_is_too_long_is_refused_before_anything_is_written() {
    let folder = TestFolder::new("long-name");
    let readings = [reading(60, "garden", 1), reading(60, &"n".repeat(1_001), 1)];
    for _time in 0..2 {
        let before = fs::read(file_in(&folder)).ok();
        let refusal = add(&file_in(&folder), &readings).unwrap_err().to_string();
        let shown = "n".repeat(40);
        assert_eq!(refusal, format!("a sensor has a name of 1001 bytes, 1000 at most: {shown}…"));
        assert_eq!(fs::read(file_in(&folder)).ok(), before);
        add(&file_in(&folder), &readings[..1]).unwrap();
    }
}
