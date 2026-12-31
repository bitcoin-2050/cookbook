use bitcoin2050_utxo_store::{BlockChanges, BlockTag};

use super::points::DAYS_BEFORE_THE_END;
#[cfg(unix)]
use super::test_folder::see_each_file_that_is_closed;
use super::test_folder::{
    TestFolder, leave_a_start_that_was_killed, lose_the_last_steps, see_each_damage,
};
use super::*;

fn opened(folder: &TestFolder) -> Points {
    Points::open_or_make(&folder.0).unwrap()
}

const MONDAY: &str = include_str!("monday.txt");
const TUESDAY: &str = include_str!("tuesday.txt");

fn points_of(points: &Points, customer: &str) -> u64 {
    points.balances().unwrap().get(customer).map_or(0, |balance| balance.points)
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, Box<dyn Error>>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_points_are_earned_and_used() {
    let folder = TestFolder::new("passing");
    assert_eq!(opened(&folder).close(MONDAY).unwrap(), 1);
    assert_eq!(opened(&folder).close(TUESDAY).unwrap(), 2);
    let points = opened(&folder);
    assert_eq!(points_of(&points, "ada"), 120 + 30 - 140);
    assert_eq!(points_of(&points, "grace"), 350);
    // Its first letter is the one that the store would drop.
    assert_eq!(points_of(&points, "jean"), 80);
}

#[test]
fn passing_the_oldest_points_are_used_first() {
    let folder = TestFolder::new("oldest");
    let mut points = opened(&folder);
    points.close("ada +100").unwrap();
    points.close("# the second day\nada +100").unwrap();
    points.close("ada -130").unwrap();
    // Those of the first day are gone: the next to end are of the second.
    let expected = Balance { points: 70, first_end: DAYS_BEFORE_THE_END + 1 };
    assert_eq!(points.balances().unwrap()["ada"], expected);
}

/// The names of those who have the most.
fn top(points: &Points, count: usize) -> Vec<String> {
    points.top(count).unwrap().into_iter().map(|(customer, _)| customer).collect()
}

/// What each earned on two days counts together, and nobody who used all of it is there.
#[test]
fn passing_who_has_the_most_comes_first() {
    let folder = TestFolder::new("top");
    let mut points = opened(&folder);
    assert_eq!(top(&points, 3), Vec::<String>::new());
    points.close("ada +60\ngrace +100\njean +5\n").unwrap();
    points.close("ada +60\njean -5\nzoe +1\n").unwrap();
    let first = ("ada".to_owned(), Balance { points: 120, first_end: DAYS_BEFORE_THE_END });
    assert_eq!(points.top(1).unwrap(), [first]);
    assert_eq!(top(&points, 2), ["ada", "grace"]);
    assert_eq!(top(&points, 1_000), ["ada", "grace", "zoe"]);
}

#[test]
fn breaking_a_ranking_of_nobody_is_refused() {
    assert_eq!(customers_in("10"), Ok(10));
    for wrong in ["0", "-1", "ten", "1.5", ""] {
        let words = format!("{wrong}: give a number of customers, from 1");
        assert_eq!(customers_in(wrong), Err(words));
    }
}

/// Two hundred customers with as many points as others, sent in another order each time: the place of each one is always the same.
#[test]
fn derived_equals_are_always_in_the_same_order() {
    let names: Vec<String> = (0..200).map(|customer| format!("c{customer:03}")).collect();
    let line = |place: usize| format!("{} +{}\n", names[place], 10 + place % 2);
    let odd = names.iter().skip(1).step_by(2);
    let expected: Vec<String> = odd.chain(names.iter().step_by(2)).cloned().collect();
    for step in [1, 7, 199] {
        let folder = TestFolder::new(&format!("equals-{step}"));
        let mut points = opened(&folder);
        points.close(&(0..200).map(|turn| line(turn * step % 200)).collect::<String>()).unwrap();
        for count in [1, 99, 100, 101, 200] {
            assert_eq!(top(&points, count), expected[..count]);
        }
    }
}

/// The one who was first loses the place on Tuesday, and has it again once Tuesday is taken back.
#[test]
fn inverse_a_day_taken_back_gives_the_places_back() {
    let folder = TestFolder::new("places");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    let monday = points.top(3).unwrap();
    points.close("grace -300\n").unwrap();
    assert_eq!(top(&points, 3), ["ada", "jean"]);
    points.take_back().unwrap();
    assert_eq!(points.top(3).unwrap(), monday);
}

/// Everybody is there, whatever the count, and to look changes nothing.
#[test]
fn neutral_the_ranking_of_all_is_the_list_of_all() {
    let folder = TestFolder::new("ranking");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    let all: std::collections::BTreeMap<String, Balance> =
        points.top(usize::MAX).unwrap().into_iter().collect();
    assert_eq!(all, points.balances().unwrap());
    assert_eq!(points.last_day(), 1);
}

#[test]
fn breaking_one_wrong_line_refuses_the_whole_day() {
    let folder = TestFolder::new("breaking");
    let mut points = opened(&folder);
    points.close("ada +100").unwrap();
    let refused = refusal(points.close("grace +5\nada -101\n"));
    assert_eq!(refused, "line 2: ada has 100 points");
    for line in [
        "ada",
        "ada 5",
        "ada +",
        "ada +5 more",
        "ada +-5",
        " +5",
        "ada ++5",
        "ada -+5",
        "ada +5 -3",
        "ada +5 +5",
    ] {
        assert_eq!(refusal(points.close(&format!("{line}\n"))), "line 1: not like `ada +120`");
    }
    for line in ["ada +4294967296", "ada -8000000120", "ada +99999999999999999999999"] {
        let expected = "line 1: more than 4294967295 points on a line";
        assert_eq!(refusal(points.close(&format!("{line}\n"))), expected);
    }
    assert_eq!((points_of(&points, "ada"), points_of(&points, "grace")), (100, 0));
    assert_eq!(points.last_day(), 1);
}

/// What the disk would not take is refused before the file of the day is written: later, no day could be closed any more, nor taken back.
#[test]
fn breaking_what_the_folder_cannot_hold_is_refused_with_its_line() {
    let folder = TestFolder::new("too-much");
    let mut points = opened(&folder);
    let (longest, too_long) = ("x".repeat(9_999), "x".repeat(10_000));
    let refused = refusal(points.close(&format!("ada +1\n{too_long} +5\n")));
    assert_eq!(refused, "line 2: this name is too long");
    let most_of_a_line = "ada +4294967295\n";
    let refused = refusal(points.close(&most_of_a_line.repeat(500_000)));
    assert_eq!(refused, "line 488945: ada would earn more than 2100000000000000 points in a day");
    assert!(!points.file_of(1).exists());

    points.close(&format!("{}{longest} +5\n", most_of_a_line.repeat(488_944))).unwrap();
    drop(points);
    let mut points = Points::open(&folder.0).unwrap();
    assert_eq!(points_of(&points, &longest), 5);
    assert_eq!(points_of(&points, "ada"), 488_944 * 4_294_967_295);
    assert_eq!(points.take_back().unwrap(), 1);
}

#[test]
fn breaking_the_first_day_and_a_damaged_file_cannot_be_taken_back() {
    let folder = TestFolder::new("damaged");
    let mut points = opened(&folder);
    assert_eq!(refusal(points.take_back()), "no day is closed");
    points.close(MONDAY).unwrap();
    let file = points.file_of(1);
    let written = fs::read_to_string(&file).unwrap();
    fs::write(&file, written.replace("after 1 1", "after 1 9")).unwrap();
    assert_eq!(refusal(points.take_back()), format!("{}: damaged", file.display()));
    assert_eq!(points_of(&points, "ada"), 150);
}

#[test]
fn breaking_the_same_file_twice_does_not_count_twice() {
    let folder = TestFolder::new("twice");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    let refused = refusal(points.close(MONDAY));
    assert!(refused.starts_with("day 1 was closed with these same lines"), "{refused}");
    assert_eq!(points_of(&points, "ada"), 150);
    points.close(&format!("# Tuesday\n{MONDAY}")).unwrap();
    assert_eq!(points_of(&points, "ada"), 300);
}

/// The disk loses the end of the points: the files of the days give them back, those of a day taken back left out.
#[test]
fn breaking_a_damaged_folder_is_counted_again_from_the_days() {
    let folder = TestFolder::new("count-again");
    let mut points = opened(&folder);
    for day in 0..40 {
        points.close(&format!("ada +{day}\njean +1\n")).unwrap();
    }
    points.take_back().unwrap();
    points.close("jean -5").unwrap();
    points.take_back().unwrap();
    let expected = (points.last_day(), points.balances().unwrap());
    drop(points);
    lose_the_last_steps(&folder.0.join("lots"));
    assert!(refusal(Points::open(&folder.0)).ends_with("with `count-again`"));
    for damaged in ["lots.damaged-1", "lots.damaged-2"] {
        let points = Points::count_again(&folder.0).unwrap();
        assert_eq!((points.last_day(), points.balances().unwrap()), expected);
        assert!(folder.0.join(damaged).exists());
    }
}

/// The points are gone, and the files of two days are there: a third day is not the first one of a new folder.
#[test]
fn breaking_points_that_are_lost_are_no_new_start() {
    let folder = TestFolder::new("lost");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    points.close(TUESDAY).unwrap();
    let (balances, first) = (points.balances().unwrap(), points.file_of(1));
    drop(points);
    let monday = fs::read_to_string(&first).unwrap();
    fs::remove_dir_all(folder.0.join("lots")).unwrap();
    for refused in [refusal(Points::open_or_make(&folder.0)), refusal(Points::open(&folder.0))] {
        assert!(refused.contains("Nothing was changed. Count the points again"), "{refused}");
    }
    assert_eq!(fs::read_to_string(&first).unwrap(), monday);
    assert_eq!(Points::count_again(&folder.0).unwrap().balances().unwrap(), balances);
}

#[test]
fn breaking_the_file_of_a_day_that_is_missing_is_named() {
    let folder = TestFolder::new("day-lost");
    let mut points = opened(&folder);
    for day in [MONDAY, TUESDAY, "ada +1\n"] {
        points.close(day).unwrap();
    }
    let (balances, file) = (points.balances().unwrap(), points.file_of(2));
    fs::remove_file(&file).unwrap();
    let expected =
        format!("{}: missing. Nothing was changed. Put back your last copy", file.display());
    let refused = refusal(points.take_back());
    assert!(refused.starts_with(&expected), "{refused}");
    drop(points);
    for refused in
        [refusal(Points::open_or_make(&folder.0)), refusal(Points::count_again(&folder.0))]
    {
        assert!(refused.starts_with(&expected), "{refused}");
    }
    // What each customer has is still there to read, for a new folder.
    assert_eq!(Points::open(&folder.0).unwrap().balances().unwrap(), balances);
}

/// One day is damaged: the points that were right were put aside before anybody read it, and the bakery could do nothing any more.
#[test]
fn breaking_a_count_that_cannot_end_changes_nothing() {
    let folder = TestFolder::new("count-stopped");
    let mut points = opened(&folder);
    for day in [MONDAY, TUESDAY, "ada +1\n"] {
        points.close(day).unwrap();
    }
    let (balances, file) = (points.balances().unwrap(), points.file_of(2));
    drop(points);
    fs::write(&file, "ada +").unwrap();
    let expected = format!(
        "{}: damaged. Nothing was changed. Put back your last copy of the folder",
        file.display()
    );
    assert_eq!(refusal(Points::count_again(&folder.0)), expected);
    assert_eq!(Points::open(&folder.0).unwrap().balances().unwrap(), balances);
}

/// The points know of a last day whose file is gone: counted again without it, they lost that day, and nobody was told.
#[test]
fn breaking_the_last_day_is_missed_too() {
    let folder = TestFolder::new("last-day-lost");
    let mut points = opened(&folder);
    for day in [MONDAY, TUESDAY, "ada +1\n"] {
        points.close(day).unwrap();
    }
    let (balances, file) = (points.balances().unwrap(), points.file_of(3));
    drop(points);
    fs::remove_file(&file).unwrap();
    let expected = format!("{}: missing. Nothing was changed.", file.display());
    let refused = refusal(Points::count_again(&folder.0));
    assert!(refused.starts_with(&expected), "{refused}");
    assert_eq!(Points::open(&folder.0).unwrap().balances().unwrap(), balances);
}

/// Somebody else has the folder for a moment: the evening waits for its turn, and has its answer.
#[test]
fn passing_a_folder_that_is_in_use_is_opened_in_turn() {
    let folder = TestFolder::new("turns");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    std::thread::scope(|scope| {
        let evening =
            scope.spawn(|| Points::open_or_make(&folder.0).unwrap().close(TUESDAY).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!evening.is_finished());
        drop(points);
        assert_eq!(evening.join().unwrap(), 2);
    });
}

#[test]
fn breaking_nobody_counts_again_while_a_day_is_closed() {
    let folder = TestFolder::new("both");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    let refused = refusal(Points::count_again(&folder.0));
    assert_eq!(refused, "another program is counting the points: try again");
    points.close(TUESDAY).unwrap();
    assert!(!folder.0.join("lots.damaged-1").exists());
}

#[test]
fn breaking_each_file_that_is_damaged_is_told() {
    let folder = TestFolder::new("each-damage");
    opened(&folder).close(MONDAY).unwrap();
    let ways_out = ["Nothing was changed. Count the points again"];
    see_each_damage(&folder.0.join("lots"), 1, &ways_out, |copy| {
        let shop = TestFolder::new("each-damage-shop");
        fs::create_dir_all(shop.0.join("days")).unwrap();
        fs::copy(folder.0.join("days/1.txt"), shop.0.join("days/1.txt")).unwrap();
        fs::rename(copy, shop.0.join("lots")).unwrap();
        let points = Points::open_or_make(&shop.0).map(|points| points.last_day().into());
        fs::rename(shop.0.join("lots"), copy).unwrap();
        points.map_err(|error| error.to_string())
    });
}

#[cfg(unix)]
#[test]
fn neutral_a_file_that_may_not_be_read_is_not_a_damage() {
    let folder = TestFolder::new("closed");
    opened(&folder).close(MONDAY).unwrap();
    see_each_file_that_is_closed(&folder.0.join("lots"), || {
        let points = Points::open(&folder.0).map_err(|error| error.to_string())?;
        Ok(points.last_day().into())
    });
}

/// Whoever may write in the folder of the days leads the next one over a file of ours.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_the_file_of_a_day_is_not_followed() {
    let folder = TestFolder::new("link");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    let (thesis, file) = (folder.0.join("thesis"), points.file_of(2));
    fs::write(&thesis, "years of work").unwrap();
    std::os::unix::fs::symlink(&thesis, file.with_extension("unfinished")).unwrap();
    points.close(TUESDAY).unwrap();
    assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    assert!(file.is_file() && !file.is_symlink());
}

/// The power goes off once the file of the day is on the disk, and before its points are.
#[test]
fn neutral_a_day_that_was_cut_in_the_middle_is_closed() {
    let folder = TestFolder::new("cut");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    points.close(TUESDAY).unwrap();
    let (balances, file) = (points.balances().unwrap(), points.file_of(2));
    let tuesday = fs::read_to_string(&file).unwrap();
    points.take_back().unwrap();
    drop(points);
    fs::write(&file, tuesday).unwrap();
    let mut points = opened(&folder);
    assert_eq!((points.last_day(), points.balances().unwrap()), (2, balances));
    assert!(refusal(points.close(TUESDAY)).starts_with("day 2 was closed with these same lines"));
}

/// The first evening was killed in its first instants: the day is closed the next time.
#[test]
fn inverse_a_first_evening_that_was_killed_is_done_again() {
    let folder = TestFolder::new("killed");
    leave_a_start_that_was_killed(&folder.0.join("lots"));
    let mut points = opened(&folder);
    assert_eq!((points.close(MONDAY).unwrap(), points_of(&points, "ada")), (1, 150));
}

/// The disk failed before any day was closed. There is nothing to count again, and the program does not send there.
#[test]
fn breaking_a_damage_before_the_first_day_has_a_way_out() {
    let folder = TestFolder::new("damage-first");
    drop(opened(&folder));
    fs::write(folder.0.join("lots/MANIFEST"), "damaged").unwrap();
    let way_out =
        "Put back your last copy of the folder, or remove it if no day was ever closed in it";
    for refused in [
        refusal(Points::open_or_make(&folder.0)),
        refusal(Points::open(&folder.0)),
        refusal(Points::count_again(&folder.0)),
    ] {
        assert!(refused.ends_with(way_out) && !refused.contains("count-again"), "{refused}");
    }
    fs::remove_dir_all(&folder.0).unwrap();
    assert_eq!(opened(&folder).close(MONDAY).unwrap(), 1);
}

#[test]
fn neutral_a_folder_typed_wrong_is_not_made() {
    let folder = TestFolder::new("typo");
    assert_eq!(refusal(Points::open(&folder.0)), "no day was ever closed in this folder");
    assert!(!folder.0.exists());
}

#[test]
fn neutral_a_day_without_a_line_changes_nobody() {
    let folder = TestFolder::new("neutral");
    let mut points = opened(&folder);
    points.close(MONDAY).unwrap();
    let before = points.balances().unwrap();
    points.close("").unwrap();
    points.close("").unwrap();
    assert_eq!(points.balances().unwrap(), before);
}

/// Tills end their file with an empty line, and customers have a first name and a last one.
#[test]
fn passing_empty_lines_and_names_with_spaces_are_fine() {
    let folder = TestFolder::new("spaces");
    let mut points = opened(&folder);
    points.close("ada lovelace +120\r\n\r\n  ada +5 \nada lovelace  -20\n\n").unwrap();
    points.close("ada lovelace -1\n \n").unwrap();
    // This one is on the note of the counter, and is no note for people.
    points.close("  # Tuesday\n#12 +7\n").unwrap();
    for (customer, expected) in [("ada lovelace", 99), ("ada", 5), ("#12", 7)] {
        assert_eq!(points_of(&points, customer), expected);
    }
    assert_eq!(points.balances().unwrap().len(), 3);
    points.take_back().unwrap();
    points.take_back().unwrap();
    drop(points);
    let points = Points::count_again(&folder.0).unwrap();
    assert_eq!(points_of(&points, "ada lovelace"), 100);
}

/// Excel, and some editors under Windows, write a mark that nobody sees in front of the first name.
#[test]
fn neutral_the_mark_of_a_text_file_is_no_part_of_a_name() {
    let folder = TestFolder::new("mark");
    let mut points = opened(&folder);
    points.close("\u{feff}ada +5\n").unwrap();
    points.close("ada +1\n").unwrap();
    assert_eq!(points_of(&points, "ada"), 6);
}

/// The power went on a Sunday evening, and the same command was given again: the day counted twice, and all the points ended one day sooner.
#[test]
fn breaking_a_day_without_anybody_does_not_count_twice_once_it_has_a_date() {
    let folder = TestFolder::new("dated-sunday");
    let mut points = opened(&folder);
    assert_eq!(points.close("ada +10\n").unwrap(), 1);
    assert_eq!(points.close("# 27 December 2026\n").unwrap(), 2);
    let words = "day 2 was closed with these same lines. If it is right, add a line `# the date`";
    assert_eq!(refusal(points.close("# 27 December 2026\n")), words);
    assert_eq!(points.close("# 28 December 2026\n").unwrap(), 3);
    assert_eq!([points.close("").unwrap(), points.close("").unwrap()], [4, 5]);
}

/// Nobody came, two days in a row: the till gives the same empty file.
#[test]
fn neutral_a_file_of_empty_lines_is_a_day_without_anybody() {
    let folder = TestFolder::new("empty-lines");
    let mut points = opened(&folder);
    assert_eq!((points.close("\n").unwrap(), points.close("\n").unwrap()), (1, 2));
    assert!(points.balances().unwrap().is_empty());
}

#[test]
fn inverse_every_day_can_be_taken_back_and_closed_again() {
    let folder = TestFolder::new("inverse");
    let mut points = opened(&folder);
    let days = [MONDAY, TUESDAY, "ada +5\nada -5\n", "jean -80\ngrace -320\n"];
    let mut balances = vec![points.balances().unwrap()];
    for day in days {
        points.close(day).unwrap();
        balances.push(points.balances().unwrap());
    }
    let last = balances.pop().unwrap();
    for expected in balances.iter().rev() {
        points.take_back().unwrap();
        assert_eq!(points.balances().unwrap(), *expected);
    }
    for day in days {
        points.close(day).unwrap();
    }
    assert_eq!(points.balances().unwrap(), last);
}

#[test]
fn derived_points_end_after_a_year() {
    let folder = TestFolder::new("derived");
    let mut points = opened(&folder);
    points.close("ada +100").unwrap();
    // A year where nobody comes, in one step.
    let almost_a_year = BlockTag { height: DAYS_BEFORE_THE_END - 1, block_hash: [0; 32] };
    points.lots.apply_block_at(&BlockChanges::default(), almost_a_year).unwrap();
    // The day before the last: they can still be used, and count.
    assert_eq!(points_of(&points, "ada"), 100);
    points.close("ada -1").unwrap();
    assert_eq!(points.last_day(), DAYS_BEFORE_THE_END);
    assert_eq!(points_of(&points, "ada"), 0);
    assert_eq!(refusal(points.close("# the day after\nada -1")), "line 2: ada has 0 points");
}
