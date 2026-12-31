use bitcoin2050_partial_archives::ArchiveClasses;

use super::*;

fn share(text: &str) -> ArchiveClasses {
    ArchiveClasses::parse(text).unwrap()
}

fn list() -> Vec<String> {
    (0..20_000).map(|number| format!("tests/test_{number}.py")).collect()
}

#[test]
fn passing_every_line_is_for_one_machine() {
    let machines = ["4:0", "4:1", "4:2", "4:3"].map(share);
    for (place, line) in (0..).zip(list()) {
        let by_place = machines.iter().filter(|machine| is_mine_by_place(place, machine));
        let by_name = machines.iter().filter(|machine| is_mine_by_name(&line, machine));
        assert_eq!((by_place.count(), by_name.count()), (1, 1), "{line}");
    }
}

#[test]
fn breaking_a_share_that_does_not_exist_is_refused() {
    let refused = |text: &str| read_share(text).unwrap_err();
    assert_eq!(refused("4:4"), "4:4: of 4 parts, the last one is 3");
    assert_eq!(refused("4:1,1"), "4:1,1: the part 1 is there twice");
    assert_eq!(refused("5000:1"), "5000:1: 5000 parts are too many");
    for text in ["4", "4:", "0:0", "four:1", "4:-1", "4:0;1"] {
        let words = "write a share as 4:0,1, for the parts 0 and 1 of four";
        assert_eq!(refused(text), format!("{text}: {words}"));
    }
}

/// A film that an old camera named: its name is no text, and it has its machine like any other.
#[test]
fn passing_a_name_that_is_no_text_has_a_machine_too() {
    let owners = ["4:0", "4:1", "4:2", "4:3"].map(share);
    let has_it = |machine: &&ArchiveClasses| is_mine_by_name(b"caf\xe9.mov", machine);
    assert_eq!(owners.iter().filter(has_it).count(), 1);
}

#[test]
fn neutral_one_more_line_moves_none_of_the_others() {
    let mine = |list: &[String]| -> Vec<String> {
        list.iter().filter(|line| is_mine_by_name(line, &share("4:0"))).cloned().collect()
    };
    let before = mine(&list());
    let mut longer = list();
    longer.insert(7, "tests/a_new_one.py".to_owned());
    let mut after = mine(&longer);
    after.retain(|line| line != "tests/a_new_one.py");
    assert_eq!(before, after);
}

#[test]
fn inverse_with_two_parts_each_any_machine_may_be_off() {
    let machines = ["4:0,1", "4:1,2", "4:2,3", "4:3,0"].map(share);
    for off in 0..4 {
        let on = || machines.iter().enumerate().filter(|(place, _)| *place != off);
        assert!((0..100).all(|line| on().any(|(_, machine)| is_mine_by_place(line, machine))));
        assert!(list().iter().all(|line| on().any(|(_, machine)| is_mine_by_name(line, machine))));
    }
}

/// Everybody waits for the machine that has the most.
#[test]
fn derived_the_parts_are_of_the_same_size() {
    for part in 0..4 {
        let part = share(&format!("4:{part}"));
        assert_eq!((0..10).filter(|place| is_mine_by_place(*place, &part)).count() / 2, 1);
        let by_name = list().iter().filter(|line| is_mine_by_name(line, &part)).count();
        assert!((4_700..5_300).contains(&by_name), "{by_name}");
    }
    // The same on every machine, whatever its system: this line is in the part 2 of 4.
    let part_of =
        |line: &str| (0..4).find(|part| is_mine_by_name(line, &share(&format!("4:{part}"))));
    assert_eq!(part_of("tests/test_0.py"), Some(2));
}
