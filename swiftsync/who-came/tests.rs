use std::error::Error;

use super::*;

#[path = "../../zstd/shared/one_name.rs"]
mod one_name;

const DAYS: &str = include_str!("days.txt");

fn packed(days: &str) -> Vec<u8> {
    pack(&read_days(days).unwrap()).unwrap()
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, Box<dyn Error>>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_who_came_and_who_came_back() {
    let file = packed(DAYS);
    let days = Days::open(&file).unwrap();
    assert_eq!(days.numbers_of(2).unwrap(), [17, 42, 300]);
    // 3, 42 and 108, of 3, 17, 42, 108 and 256.
    let (first, last) = (days.numbers_of(1).unwrap(), days.numbers_of(3).unwrap());
    assert_eq!((in_both(&first, &last), first.len()), (3, 5));
}

#[test]
fn breaking_one_changed_bit_is_refused_wherever_it_is() {
    let file = packed(DAYS);
    for position in 0..file.len() {
        let mut changed = file.clone();
        changed[position] ^= 1;
        let expected = "this file is damaged, or is not one of ours";
        assert_eq!(refusal(Days::open(&changed)), expected, "byte {position}");
    }
    assert_eq!(refusal(Days::open(&file[..20])), "this file is cut");
}

#[test]
fn breaking_a_day_that_is_not_there_and_a_line_that_is_wrong_are_named() {
    let file = packed(DAYS);
    let days = Days::open(&file).unwrap();
    for day in [0, 4, u32::MAX] {
        assert_eq!(refusal(days.numbers_of(day)), format!("{day}: give a day from 1 to 3"));
    }
    assert_eq!(
        read_days("1 2\n3 ada\n").unwrap_err(),
        "day 2: ada is not a whole number from 0 to 4294967295"
    );
    assert_eq!(
        read_days("5 -1\n").unwrap_err(),
        "day 1: -1 is not a whole number from 0 to 4294967295"
    );
}

/// The export failed, and a file without a day took the name of the month.
#[test]
fn breaking_an_empty_file_of_days_is_not_packed() {
    let place =
        |name: &str| std::env::temp_dir().join(format!("who-came-{}-{name}", std::process::id()));
    let (days, packed) = (place("days"), place("packed"));
    std::fs::write(&days, "").unwrap();
    let words = ["pack", days.to_str().unwrap(), packed.to_str().unwrap()];
    let refused = refusal(answer(&words));
    assert!(refused.ends_with("this file is empty: there is no day to pack"), "{refused}");
    assert!(!packed.exists());
    std::fs::remove_file(days).unwrap();
}

#[test]
fn neutral_the_order_of_a_line_and_a_number_twice_change_nothing() {
    assert_eq!(packed("42 17 300 17\n"), packed("17 42 300\n"));
}

/// Members beyond a hundred thousand: on each side of a page, and as far as a number goes.
#[test]
fn inverse_every_number_comes_back_large_ones_too() {
    for text in ["0 111110\n\n5\n", "99999 100000 100001 3000000\n7\n\n199999 200000\n"] {
        let file = packed(text);
        let days = Days::open(&file).unwrap();
        let expected = read_days(text).unwrap();
        assert_eq!(days.day_count() as usize, expected.len());
        for (day, numbers) in (1..).zip(&expected) {
            assert_eq!(&days.numbers_of(day).unwrap(), numbers, "day {day}");
        }
    }
}

/// Numbers drawn anywhere up to four thousand million, as a system may give them: each of the thirty days takes little more than for small
/// ones. Written one after the other in four bytes, they would take 1.2 MB.
#[test]
fn derived_large_numbers_far_from_one_another_take_little_more() {
    let mut last = 1_u64;
    let mut draw = || {
        last = last * 48_271 % 2_147_483_647; // a well known generator, always the same
        u32::try_from(last * 2).unwrap()
    };
    let members: Vec<u32> = (0..50_000).map(|_| draw()).collect();
    let days: Vec<Vec<u32>> = (0..30)
        .map(|_| (0..10_000).map(|_| members[draw() as usize % members.len()]).collect())
        .collect();
    let file = pack(&days).unwrap();
    assert!(file.len() < 350_000, "{} bytes", file.len());
    let read = Days::open(&file).unwrap();
    for (day, numbers) in (1..).zip(&days) {
        let mut expected = numbers.clone();
        expected.sort_unstable();
        expected.dedup();
        assert_eq!(read.numbers_of(day).unwrap(), expected, "day {day}");
    }
}

/// Whoever may write in the folder leads what we write over a file of ours: the name that it has until it is whole is easy to guess.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_the_file_is_not_followed() {
    let folder = std::env::temp_dir().join(format!("who-came-link-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let (path, thesis) = (folder.join("monday"), folder.join("thesis"));
    fs::write(&thesis, "years of work").unwrap();
    let unfinished = format!("{}.{}.unfinished", path.display(), std::process::id());
    std::os::unix::fs::symlink(&thesis, unfinished).unwrap();
    write_new(path.to_str().unwrap(), b"a day").unwrap();
    assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    assert!(!path.is_symlink());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    fs::remove_dir_all(&folder).unwrap();
}

/// Another program takes the name while we write.
#[test]
fn breaking_a_file_that_came_meanwhile_is_not_replaced() {
    one_name::one_alone_takes_the_name(new_file::rename_to_free);
    one_name::one_alone_takes_the_name(new_file::rename_alone);
}

/// The file that is there already is somebody's work: it is not replaced, and the program says it in words.
#[test]
fn neutral_a_file_that_is_there_is_left_as_it_is() {
    let file = std::env::temp_dir().join(format!("who-came-{}", std::process::id()));
    let file = file.to_str().unwrap();
    write_new(file, b"first").unwrap();
    let refusal = write_new(file, b"second").unwrap_err();
    assert_eq!(refusal, format!("{file}: it is there already, and is not replaced"));
    assert_eq!(fs::read(file).unwrap(), b"first");
    fs::remove_file(file).unwrap();
}

/// One person in ten, of a hundred thousand: less than six bits for each who came.
#[test]
fn derived_a_day_takes_a_few_bits_a_person() {
    let day: Vec<String> = (0..10_000_u32).map(|n| (n * 10 + n * n % 10).to_string()).collect();
    let file = packed(&day.join(" "));
    assert!(file.len() * 8 < 6 * day.len(), "{} bytes", file.len());
}
