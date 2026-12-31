use std::collections::BTreeSet;

use bitcoin2050_partial_archives::ExtraClass;

use super::*;

const NOW: u64 = 1_800_000_000;
const ONE_DAY: u64 = 86_400;
/// Of four parts, the part 2 has one volunteer; the others have three or more.
const OTHERS: &str = "alice 4:0,1
bruno 4:1,3
chloe 4:0,3
dimitri 4:0,1,3
elena 4:2
";

fn volunteer(share: &str) -> Volunteer {
    Volunteer::from_text(&format!("name jonas\nshare {share}\ndrawn 24301\n")).unwrap()
}

/// What they are told to do, after a look at this list.
fn told(mine: &mut Volunteer, list: &str, has_room: bool, now: u64) -> Advice {
    let group = Group::of(list, mine).unwrap();
    mine.look(&group, has_room, now)
}

/// Those of a list, with `count` more who all have these parts.
fn with_many(list: &str, count: usize, share: &str) -> String {
    let many = (0..count).map(|number| format!("v{number} {share}\n"));
    list.to_owned() + &many.collect::<String>()
}

/// The first day, from this one on, of a week when it is the turn of Jonas to take this part.
fn turn_of_jonas(list: &str, part: u16, from: u64) -> u64 {
    let group = Group::of(list, &volunteer("4:0")).unwrap();
    let is_asked = |now: &u64| {
        let rare = group.rare_parts(*now);
        rare.iter().any(|rare| rare.part == part && rare.asked.iter().any(|name| name == "jonas"))
    };
    (0..1_000).map(|week| from + week * SECONDS_PER_WEEK).find(is_asked).unwrap()
}

#[test]
fn passing_the_part_that_too_few_have_is_taken() {
    let mut mine = volunteer("4:0");
    let now = turn_of_jonas(OTHERS, 2, NOW);
    assert_eq!(told(&mut mine, OTHERS, true, now), Advice::Take(2));
    assert_eq!(mine.have(2, now), Ok(None));
    assert_eq!(mine.extra, Some(ExtraClass { class: 2, since_unix_seconds: now }));
    assert_eq!(kept_by(&mine), "you keep part 0 and 2 of 4");
    assert_eq!(told(&mut mine, OTHERS, true, now), Advice::NothingToChange);
}

/// Nobody has the part 3 any more, and one volunteer has the part 2: that one can still be saved.
#[test]
fn passing_a_part_that_is_lost_gives_way_to_the_next() {
    let list = "alice 4:0,1\nbruno 4:0,1\nchloe 4:0,1\nelena 4:2\n";
    let mut mine = volunteer("4:0");
    assert_eq!(Group::of(list, &mine).unwrap().lost_parts(), [3]);
    let now = turn_of_jonas(list, 2, NOW);
    assert_eq!(told(&mut mine, list, true, now), Advice::Take(2));
    // Elena leaves before he copied it: there is nobody to copy it from.
    let list = list.replace("elena 4:2\n", "");
    assert_eq!(told(&mut mine, &list, true, now), Advice::NothingToChange);
    assert_eq!(Group::of(&list, &mine).unwrap().lost_parts(), [2, 3]);
}

/// What a volunteer keeps alone is not lost.
#[test]
fn neutral_your_own_line_in_the_list_counts_once() {
    let group = |list: &str| Group::of(list, &volunteer("4:3")).unwrap();
    for list in ["alice 4:0,1,2\n", "alice 4:0,1,2\njonas 4:3\n", "alice 4:0,1,2\njonas 4:0\n"] {
        assert!(group(list).lost_parts().is_empty());
        assert!(group(list).rare_parts(NOW).iter().all(|rare| rare.holders == 1), "{list}");
    }
}

/// One keyboard writes `é` as a letter, another one as `e` and its accent. Counted as two, a person would be a copy that does not exist.
#[test]
fn neutral_a_person_is_one_whatever_the_capitals_and_the_keyboard() {
    let zoe = |name: &str| {
        Volunteer::from_text(&format!("name {name}\nshare 4:2\ndrawn 24301\n")).unwrap()
    };
    for (own, listed) in [("Zoé", "zoé"), ("zoe\u{301}", "Zoé"), ("ZOÉ", "zoe\u{301}")] {
        let list = format!("alice 4:0,1,3\n{listed} 4:2\n");
        let group = Group::of(&list, &zoe(own)).unwrap();
        let rare = group.rare_parts(NOW);
        let holders: Vec<usize> = rare.iter().map(|rare| rare.holders).collect();
        assert_eq!(holders, [1; 4], "{own} {listed}");
        // Everybody finds the same turn, however each one wrote it.
        assert_eq!(rare, Group::of(&list, &zoe("zoé")).unwrap().rare_parts(NOW));
        let from_notepad = format!("\u{feff}{listed} 4:2\r\nalice 4:0,1,3\r\n");
        assert_eq!(rare, Group::of(&from_notepad, &zoe(own)).unwrap().rare_parts(NOW));
        let twice = format!("{own} 4:2\n{list}");
        let refused = Group::of(&twice, &volunteer("4:0")).err().unwrap();
        assert_eq!(refused, "line 3: zoé is there twice");
    }
}

#[test]
fn breaking_a_file_that_makes_no_sense_is_refused_in_words() {
    let refusal = |list: &str| Group::of(list, &volunteer("4:0")).err().unwrap();
    assert_eq!(refusal("alice"), "line 1: what do they have?");
    assert_eq!(refusal("alice 4:0\nbruno 5:1"), "line 2: the parts are not cut as yours");
    assert_eq!(refusal("alice 4:4"), "line 1: 4:4: of 4 parts, the last one is 3");
    assert_eq!(refusal("alice 4:0\nbruno 4:1\nalice 4:2"), "line 3: alice is there twice");
    let refusal = |text: &str| Volunteer::from_text(text).unwrap_err().to_string();
    assert_eq!(refusal("share 4:0\ndrawn 1\n"), "the name is missing");
    assert_eq!(refusal("name jonas\n"), "the share is missing");
    assert_eq!(refusal("name jonas\nshare 4:0\n"), "the number drawn is missing");
    assert_eq!(refusal("hello"), "this program did not write this: hello");
    let refusal = |name: &str, parts: &str| Volunteer::draw(name, parts).unwrap_err().to_string();
    assert_eq!(refusal("jonas", "many"), "how many parts is many?");
    assert_eq!(refusal("jonas b", "4"), "\"jonas b\": a name is one word, the one of the list");
}

/// The message of the first look went in a log that nobody read. The next one says the same, until the part is there.
#[test]
fn inverse_the_advice_stays_until_it_is_followed() {
    let mut mine = volunteer("4:0");
    let now = turn_of_jonas(OTHERS, 2, NOW);
    for week in 0..10 {
        let later = now + week * SECONDS_PER_WEEK;
        assert_eq!(told(&mut mine, OTHERS, true, later), Advice::Take(2));
    }
    assert_eq!(kept_by(&mine), "you keep part 0 of 4");
    assert_eq!(mine.have(1, NOW).unwrap_err(), "nobody asked you to take the part 1");
    mine.have(2, NOW).unwrap();
    assert_eq!(mine.have(2, NOW).unwrap_err(), "nobody asked you to take the part 2");
}

/// He was asked and did not do it, and others did: nobody needs one copy more.
#[test]
fn neutral_an_advice_ends_once_others_followed_it() {
    let mut mine = volunteer("4:0");
    let now = turn_of_jonas(OTHERS, 2, NOW);
    assert_eq!(told(&mut mine, OTHERS, true, now), Advice::Take(2));
    let saved = with_many(OTHERS, 2, "4:1,2");
    assert_eq!(told(&mut mine, &saved, true, now), Advice::NothingToChange);
    assert_eq!(mine, volunteer("4:0"));
}

#[test]
fn neutral_without_room_or_without_a_rare_part_nothing_changes() {
    let mut mine = volunteer("4:0");
    let now = turn_of_jonas(OTHERS, 2, NOW);
    assert_eq!(told(&mut mine, OTHERS, false, now), Advice::NothingToChange);
    let well_kept = with_many(OTHERS, 3, "4:0,1,2,3");
    assert_eq!(told(&mut mine, &well_kept, true, now), Advice::NothingToChange);
    assert_eq!(mine, volunteer("4:0"));
}

#[test]
fn inverse_the_file_read_is_the_file_written() {
    let mut mine = volunteer("4:0,3");
    assert_eq!(Volunteer::from_text(&mine.to_text()).unwrap(), mine);
    told(&mut mine, OTHERS, true, turn_of_jonas(OTHERS, 2, NOW));
    assert_eq!((mine.to_take, mine.extra), (Some(2), None));
    assert_eq!(Volunteer::from_text(&mine.to_text()).unwrap(), mine);
    mine.have(2, NOW).unwrap();
    assert!(mine.extra.is_some());
    assert_eq!(Volunteer::from_text(&mine.to_text()).unwrap(), mine);
}

/// A group of forty that reads the same list on the same day, one with another number drawn than the next.
fn forty(share: &str) -> Vec<Volunteer> {
    let text = |number: u64| {
        let drawn = number.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        format!("name v{number}\nshare {share}\ndrawn {drawn}\n")
    };
    (1..=40).map(|number| Volunteer::from_text(&text(number)).unwrap()).collect()
}

fn list_of(group: &[Volunteer]) -> String {
    let parts_of = |mine: &Volunteer| {
        let parts: Vec<String> = mine.kept().iter().map(u16::to_string).collect();
        parts.join(",")
    };
    group.iter().map(|mine| format!("{} 4:{}\n", mine.name, parts_of(mine))).collect()
}

/// Forty people see that one of them alone has a part. Two are asked to take it, others the week after, and one in three does what the
/// program asks: the part is saved, and not forty times.
#[test]
fn derived_as_many_are_asked_as_copies_are_missing() {
    let mut group = forty("4:0,1,3");
    group.push(volunteer("4:2"));
    let mut asked_before = BTreeSet::new();
    let mut weeks = 0;
    loop {
        let (list, now) = (list_of(&group), NOW + weeks * SECONDS_PER_WEEK);
        let mut asked = BTreeSet::new();
        for (number, mine) in group.iter_mut().enumerate() {
            let is_new = mine.to_take.is_none();
            if told(mine, &list, true, now) == Advice::Take(2) {
                if is_new {
                    asked.insert(mine.name.clone());
                }
                if number % 3 == 0 {
                    mine.have(2, now).unwrap();
                }
            }
        }
        if weeks == 0 {
            assert_eq!(asked.len(), 2, "{asked:?}");
        }
        assert!(asked.len() <= 2 && asked.is_disjoint(&asked_before), "{asked:?}");
        asked_before.extend(asked);
        let copies = group.iter().filter(|mine| mine.kept().contains(&2)).count();
        assert!(copies <= 4, "{copies}");
        if copies >= 3 {
            break;
        }
        weeks += 1;
        assert!(weeks < 30, "nobody saved it");
    }
}

/// Two hundred volunteers took the part 2. The next month, the part 1 is the rare one.
#[test]
fn derived_a_part_is_kept_a_month_then_left_by_a_few_at_a_time() {
    let extra = |mut mine: Volunteer| {
        mine.extra = Some(ExtraClass { class: 2, since_unix_seconds: NOW });
        mine
    };
    let list = "chloe 4:0,3\ndimitri 4:0,3\nelena 4:1\n";
    let left_after = |days: u64| {
        let now = NOW + days * ONE_DAY;
        let mut group: Vec<Volunteer> = forty("4:0").into_iter().map(extra).collect();
        let list = list_of(&group) + list;
        let leaves = |mine: &mut Volunteer| {
            // Their disk is full: they take a part in the place of another.
            let is_leaving = told(mine, &list, false, now) == Advice::Take(1);
            assert!(!is_leaving || mine.have(1, now) == Ok(Some(2)));
            is_leaving
        };
        group.iter_mut().filter_map(|mine| leaves(mine).then_some(())).count()
    };
    assert_eq!(left_after(29), 0);
    let by_week: Vec<usize> = (0..500).map(|week| left_after(31 + 7 * week)).collect();
    assert!(by_week.iter().all(|left| *left <= 2), "{by_week:?}");
    assert!(by_week.iter().any(|left| *left > 0));
}

#[test]
fn derived_volunteers_who_join_do_not_all_draw_the_same_part() {
    let draw = || Volunteer::draw("ana", "4").unwrap().share.kept().clone();
    let drawn: BTreeSet<u16> = (0..200).flat_map(|_| draw()).collect();
    assert_eq!(drawn, BTreeSet::from([0, 1, 2, 3]));
}
