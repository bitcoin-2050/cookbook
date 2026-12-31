use std::ffi::OsString;

use order::{Group, MOST, NoOrder, Thing, best_order, best_that_fit, groups_of_family};
use plan::Milestone;

use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

const SHOP: &str = "task,worth,days,needs
accounts,0,5,
cart,30,6,accounts
payment,90,8,cart
search,16,9,
legal page,5,1,
";

/// The words of a refusal.
fn refusal(table: &str) -> String {
    let list = match List::from_text(table) {
        Ok(list) => list,
        Err(error) => return error,
    };
    list.in_words(&milestones(&list.things).unwrap_err())
}

fn arguments(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn people(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).unwrap()
}

/// Numbers that look random, and are the same at each run.
struct Draws(u64);

impl Draws {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
        (self.0 >> 33) as usize % limit
    }

    fn amount(&mut self, limit: usize) -> i64 {
        i64::try_from(self.below(limit)).unwrap()
    }

    /// Each thing after the first may need one or two of those before it.
    fn things(&mut self, count: usize) -> Vec<Thing> {
        let mut things = Vec::new();
        for place in 0..count {
            let mut needs = Vec::new();
            if place > 0 && self.below(5) > 0 {
                needs.push(self.below(place));
            }
            if place > 1 && self.below(3) == 0 {
                needs.push(self.below(place));
            }
            let (brings, takes) = (self.amount(50), 1 + self.amount(12));
            things.push(Thing { brings, takes, needs });
        }
        things
    }
}

/// The most that any choice of things, with all that they need, brings within `room`.
fn most_within(things: &[Thing], room: i64) -> i64 {
    let mut most = 0;
    for choice in 0_u32..1 << things.len() {
        let is_chosen = |place: usize| choice >> place & 1 == 1;
        let chosen = || things.iter().enumerate().filter(|(place, _)| is_chosen(*place));
        let is_possible = chosen().all(|(_, one)| one.needs.iter().all(|&need| is_chosen(need)));
        if is_possible && chosen().map(|(_, one)| one.takes).sum::<i64>() <= room {
            most = most.max(chosen().map(|(_, one)| one.brings).sum());
        }
    }
    most
}

/// Everything is there once, after what it needs.
fn assert_is_possible(things: &[Thing], order: &[usize], context: &str) {
    let mut is_in = vec![false; things.len()];
    for &place in order {
        assert!(things[place].needs.iter().all(|&need| is_in[need]), "{context}: {place}");
        assert!(!std::mem::replace(&mut is_in[place], true), "{context}: {place} is there twice");
    }
}

/// What an order has brought, added up over the time: the higher, the sooner it brings.
fn area(things: &[Thing], order: &[usize]) -> i64 {
    let mut left: i64 = things.iter().map(|thing| thing.takes).sum();
    let mut area = 0;
    for &place in order {
        left -= things[place].takes;
        area += things[place].brings * left;
    }
    area
}

fn flat(things: &[Thing]) -> Vec<usize> {
    best_order(things).unwrap().into_iter().flat_map(|group| group.members).collect()
}

#[test]
fn passing_what_pays_for_its_needs_comes_with_them() {
    let list = List::from_text(SHOP).unwrap();
    let milestones = milestones(&list.things).unwrap();
    assert_eq!(list.names_of(&milestones[0].tasks), ["accounts", "cart", "payment"]);
    assert_eq!((milestones[0].worth, milestones[0].day), (120, 19));
    assert_eq!(list.names_of(&milestones[1].tasks), ["legal page"]);
    assert_eq!(list.names_of(&milestones[2].tasks), ["search"]);
}

#[test]
fn passing_the_list_of_a_spreadsheet_is_read_as_it_is() {
    let with_semicolons = "\u{feff}task;worth;days;needs\r\n\
        \"cart; and basket\";30;6;\"accounts;\"\"old\"\" shop\"\r\n\r\n\
        accounts;0;5;\r\n\"\"\"old\"\" shop\";0;done;\r\n";
    let list = List::from_text(with_semicolons.replace("\"cart; and basket\"", "cart").as_str());
    let list = list.unwrap();
    assert_eq!(list.names, ["cart", "accounts"]);
    assert_eq!(list.things[0].needs, [1], "what is done is no longer waited for");
    let list = List::from_text(with_semicolons).unwrap();
    assert_eq!(list.names[0], "cart; and basket");
    // Some spreadsheets write a capital letter by themselves.
    let list = List::from_text(&with_semicolons.replace(";done;", ";Done;")).unwrap();
    assert_eq!(list.names, ["cart; and basket", "accounts"]);
}

/// A space, and the two that no line is cut at: which one depends on the spreadsheet.
#[test]
fn passing_thousands_with_spaces_and_cells_between_tabs_are_read() {
    for space in [' ', '\u{a0}', '\u{202f}'] {
        let table =
            format!("task\tworth, in euros\tdays\tneeds\ncart\t1{space}250{space}000\t6\t\n");
        let list = List::from_text(&table).unwrap();
        assert_eq!((list.things[0].brings, list.things[0].takes), (1_250_000, 6));
    }
}

#[test]
fn passing_several_people_share_the_tasks() {
    let list = List::from_text(SHOP).unwrap();
    let turns = shared_out(&list.things, people(2)).unwrap();
    let told: Vec<_> = turns
        .iter()
        .map(|turn| (list.names[turn.task].as_str(), turn.person, turn.start, turn.end))
        .collect();
    assert_eq!(
        told,
        [
            ("accounts", 0, 0, 5),
            ("legal page", 1, 0, 1),
            ("search", 1, 1, 10),
            ("cart", 0, 5, 11),
            ("payment", 0, 11, 19),
        ]
    );
}

#[test]
fn breaking_a_list_that_makes_no_sense_is_refused_in_words() {
    let with = |lines: &str| refusal(&format!("task,worth,days,needs\n{lines}"));
    assert_eq!(refusal(""), "this list is empty");
    assert_eq!(
        refusal("cart,30,6,\npayment,90,8,cart"),
        "line 1: titles are expected, and this is a line of the list"
    );
    assert_eq!(
        with("cart, and basket,30,6,"),
        "line 2: 5 cells, and 4 are expected. Put a name that has a , in quotes"
    );
    assert_eq!(with("\"cart,30,6,"), "line 2: a quote is never closed");
    assert_eq!(
        with("cart,-5,6,"),
        "line 2: `-5` in the column `worth`: a whole number from 0 to 4398046511104 is expected"
    );
    assert_eq!(
        with("cart,30,0,"),
        "line 2: `0` in the column `days`: a whole number from 1 to 4398046511104 is expected"
    );
    // Left empty, it would pass for the shortest task of all.
    assert_eq!(
        with("cart,30,,"),
        "line 2: `` in the column `days`: a whole number from 1 to 4398046511104 is expected"
    );
    assert_eq!(
        with("cart,30,3.5,"),
        "line 2: `3.5` in the column `days`: a whole number from 1 to 4398046511104 is expected. Count in a smaller unit, hours for days or cents for euros"
    );
    assert_eq!(
        with("cart,30,\"3,500\","),
        "line 2: `3,500` in the column `days`: a whole number from 1 to 4398046511104 is expected. For a thousand, write 1000. For a part of one, count in a smaller unit"
    );
    assert_eq!(
        with("cart,30,5000000000000,"),
        "line 2: `5000000000000` in the column `days`: a whole number from 1 to 4398046511104 is expected. Count in a larger unit, days for hours or megabytes for kilobytes"
    );
    assert_eq!(
        with("cart,3 0,6,"),
        "line 2: `3 0` in the column `worth`: a whole number from 0 to 4398046511104 is expected"
    );
    assert_eq!(
        refusal("task;worth;days;needs\npayment;90;8;cart;basket"),
        "line 2: 5 cells, and 4 are expected. Put a name or needs that have a ; in quotes"
    );
    assert_eq!(with("cart,30,6,\n ,3,6,"), "line 3: the name is missing");
    assert_eq!(with("cart,30,6,\ncart,3,6,"), "line 3: `cart` is there twice");
    assert_eq!(with("cart,30,6,basket"), "line 2: it needs `basket`, which is not in the list");
    assert_eq!(with("cart,30,6,cart"), "line 2: `cart` needs itself");
    assert_eq!(
        with("cart,30,6,delivery\npayment,90,8,cart\ndelivery,1,1,payment\nsearch,1,1,cart"),
        "line 2: none can come first: `cart` needs `delivery` needs `payment` needs `cart`"
    );
}

/// "none can come first" was said without the file, nor the line.
#[test]
fn breaking_a_circle_is_told_with_its_file() {
    let path = std::env::temp_dir().join(format!("order-tasks-circle-{}.csv", std::process::id()));
    std::fs::write(
        &path,
        "task,worth,days,needs\nsearch,1,1,\ncart,1,1,payment\npayment,1,1,cart\n",
    )
    .unwrap();
    let error = run(&[path.clone().into()]).unwrap_err().to_string();
    std::fs::remove_file(&path).unwrap();
    let circle = "none can come first: `cart` needs `payment` needs `cart`";
    assert_eq!(error, format!("{}: line 3: {circle}", path.display()));
}

/// `paint; left wing` was cut in two, and the list refused.
#[test]
fn passing_a_name_that_has_the_sign_between_needs_can_be_needed() {
    let read = |needs: &str| {
        let lines = "\"paint; left wing\",0,2,\npaint,0,1,\nleft wing,0,3,\ndone; before,0,done,\n";
        List::from_text(&format!("task,worth,days,needs\n{lines}fly,9,1,\"{needs}\"\n"))
    };
    for (needs, expected) in [
        ("paint; left wing", vec![0]),
        ("left wing;paint; left wing", vec![2, 0]),
        ("paint;done; before;left wing;", vec![1, 2]),
        (" ;left wing ; paint", vec![2, 1]),
        ("", vec![]),
    ] {
        assert_eq!(read(needs).unwrap().things[3].needs, expected, "{needs}");
    }
    let refused = read("paint; right wing").err().unwrap();
    assert_eq!(refused, "line 6: it needs `right wing`, which is not in the list");
}

/// Each number is one that is taken, and their sum went round to a small one, or to one below zero.
#[test]
fn breaking_a_sum_that_cannot_be_counted_is_never_a_false_one() {
    let large = Thing { brings: MOST, takes: 1, needs: Vec::new() };
    let most_of_them = usize::try_from(i64::MAX / MOST).unwrap();
    assert_eq!(best_that_fit(&vec![large.clone(); most_of_them], 5).unwrap().len(), 5);
    let too_many = vec![large; most_of_them + 1];
    assert_eq!(best_order(&too_many).unwrap_err(), NoOrder::TooMuchInAll);
    let long = Thing { brings: 1, takes: MOST, needs: Vec::new() };
    assert_eq!(best_order(&vec![long; most_of_them + 1]).unwrap_err(), NoOrder::TooMuchInAll);
}

#[test]
fn breaking_arguments_that_are_missing_or_wrong_are_refused() {
    let refusal = |words: &[&str]| run(&arguments(words)).unwrap_err().to_string();
    assert_eq!(refusal(&[]), "usage: order-tasks <tasks.csv> [people]");
    assert_eq!(refusal(&["tasks.csv", "0"]), "people: a number from 1 to 100");
    assert!(refusal(&["nowhere.csv"]).starts_with("nowhere.csv: "));
    let empty = std::env::temp_dir().join(format!("order-tasks-{}.csv", std::process::id()));
    std::fs::write(&empty, "task,worth,days,needs\naccounts,0,done,\n").unwrap();
    let error = refusal(&[&empty.to_string_lossy()]);
    std::fs::remove_file(&empty).unwrap();
    assert_eq!(error, format!("{}: there is no task to do", empty.display()));
}

#[test]
fn breaking_a_list_built_by_a_program_is_checked_too() {
    let thing = |brings, takes, needs| Thing { brings, takes, needs };
    let refusal = |things: &[Thing]| best_order(things).unwrap_err();
    assert_eq!(refusal(&[thing(-1, 1, vec![])]), NoOrder::BringsTooMuchOrLess(0));
    assert_eq!(refusal(&[thing(1, 0, vec![])]), NoOrder::TakesTooMuchOrNothing(0));
    assert_eq!(refusal(&[thing(1, 1, vec![1])]), NoOrder::NeedsWhatIsNotThere(0));
    assert_eq!(
        refusal(&[thing(1, 1, vec![0])]).to_string(),
        "the thing 0 of the list needs itself"
    );
}

/// A spreadsheet saves the rows that somebody left empty, between two parts of the list and after it.
#[test]
fn neutral_empty_rows_of_a_spreadsheet_are_no_tasks() {
    for (titles, row) in [("task,worth,days,needs", ",,,"), ("task;worth;days;needs", " ; ;;")] {
        let line = |line: &str| line.replace(',', &titles[4..5]);
        let text = [titles, &line("cart,30,6,"), row, "", &line("payment,90,8,cart"), row, row];
        let list = List::from_text(&text.join("\n")).unwrap();
        assert_eq!(list.names, ["cart", "payment"]);
        // The lines are still counted as the spreadsheet does.
        let text = [titles, row, &line("cart,30,x,")];
        let error = List::from_text(&text.join("\n")).err().unwrap();
        assert!(error.starts_with("line 3: `x` in the column `days`"), "{error}");
    }
}

#[test]
fn neutral_a_list_without_a_task_has_no_milestone() {
    let list = List::from_text("task,worth,days,needs\n").unwrap();
    assert!(milestones(&list.things).unwrap().is_empty());
    assert!(shared_out(&list.things, people(3)).unwrap().is_empty());
}

#[test]
fn inverse_the_list_upside_down_gives_the_same_days_and_worth() {
    let numbers = |table: &str| -> Vec<(i64, i64)> {
        let list = List::from_text(table).unwrap();
        milestones(&list.things).unwrap().iter().map(|each| (each.day, each.worth)).collect()
    };
    let (titles, tasks) = SHOP.split_once('\n').unwrap();
    let upside_down: Vec<&str> = tasks.lines().rev().collect();
    assert_eq!(numbers(SHOP), numbers(&format!("{titles}\n{}", upside_down.join("\n"))));
}

/// Against every choice there is, tried one by one.
#[test]
fn derived_nothing_is_worth_more_at_a_milestone() {
    let mut draws = Draws(1);
    for round in 0..200 {
        let tasks = draws.things(1 + round % 11);
        for milestone in milestones(&tasks).unwrap() {
            assert_eq!(milestone.worth, most_within(&tasks, milestone.day), "round {round}");
        }
        assert_is_possible(&tasks, &flat(&tasks), "alone");
        let turns = shared_out(&tasks, people(1 + round % 4)).unwrap();
        for turn in &turns {
            let end_of = |task: usize| turns.iter().find(|turn| turn.task == task).unwrap().end;
            assert!(tasks[turn.task].needs.iter().all(|&need| end_of(need) <= turn.start));
        }
        assert_eq!(turns.len(), tasks.len());
    }
}

/// Sixty-five tasks without a link are sixty-five families of one.
#[test]
fn passing_more_than_64_tasks_have_an_order() {
    let lines: String = (0..65).map(|number| format!("task {number},{number},1,\n")).collect();
    let list = List::from_text(&format!("task,worth,days,needs\n{lines}")).unwrap();
    let milestones = milestones(&list.things).unwrap();
    assert_eq!((milestones.len(), milestones[0].worth), (65, 64));
}

/// Three hundred services that all need the network, and some of them one another.
#[test]
fn passing_more_than_64_linked_tasks_have_an_order() {
    let mut draws = Draws(2);
    let mut things = draws.things(300);
    for thing in &mut things[1..] {
        thing.needs.push(0);
    }
    let order = flat(&things);
    assert_eq!(order.len(), things.len());
    assert_is_possible(&things, &order, "300 linked");
    // Without the network, only small families are left.
    let mut without: Vec<Thing> = things.clone();
    for thing in &mut without {
        thing.needs.retain(|&need| need != 0);
    }
    let (ours, bound) = (area(&things, &order), area(&without, &flat(&without)));
    assert!(ours * 100 >= bound * 99, "{ours} against {bound}, which no order reaches");
}

/// A row of tasks, each after the one before it, all after `first`.
fn row(tasks: &mut Vec<Thing>, first: usize, worths: impl Iterator<Item = i64>) {
    let mut last = first;
    for brings in worths {
        tasks.push(Thing { brings, takes: 1, needs: vec![last] });
        last = tasks.len() - 1;
    }
}

/// A payment at the end of a long way, beside small gains that come at once: 64 tasks at a time, nobody sees the payment from the start of
/// the way, and it came on day 72.
#[test]
fn passing_a_payment_at_the_end_of_a_long_way_is_not_put_off() {
    for steps in [40, 70, 100, 2_000] {
        let mut tasks = vec![Thing { brings: 0, takes: 1, needs: vec![] }];
        let payment_last = (1..=steps).map(|step| if step == steps { 10_000 } else { 0 });
        row(&mut tasks, 0, payment_last);
        row(&mut tasks, 0, (0..steps).map(|_| 1));
        let first = &milestones(&tasks).unwrap()[0];
        assert_eq!((first.day, first.worth), (steps + 1, 10_000));
    }
}

/// What is done for more than 64, played on lists of 64 and less: the good days to stop are those that the crate gives.
#[test]
fn derived_a_large_family_is_cut_where_the_crate_cuts_it() {
    let mut draws = Draws(3);
    for round in 0..300 {
        let count = 20 + draws.below(40);
        let mut things = draws.things(count);
        for thing in &mut things[1..] {
            thing.needs.push(0);
        }
        for together in [2, 3, 12] {
            let groups = groups_of_family(&things, (0..things.len()).collect(), together);
            assert_eq!(corners(&groups), corners(&best_order(&things).unwrap()), "round {round}");
            let order: Vec<usize> = groups.into_iter().flat_map(|group| group.members).collect();
            assert_eq!(order.len(), things.len());
            assert_is_possible(&things, &order, &format!("round {round}"));
        }
    }
}

/// The days when what comes next is worth less for the time that it takes, and the worth on each. Between two groups that are worth the same
/// for their time, one may stop or not.
fn corners(groups: &[Group]) -> Vec<(i64, i64)> {
    let (mut day, mut worth) = (0, 0);
    let mut corners = Vec::new();
    for (place, group) in groups.iter().enumerate() {
        day += group.takes;
        worth += group.brings;
        let is_as_good = |next: &Group| next.brings * group.takes == group.brings * next.takes;
        if !groups.get(place + 1).is_some_and(is_as_good) {
            corners.push((day, worth));
        }
    }
    corners
}

/// Trees of 65 to 400 tasks, all linked, where each needs one other: for them, the most that can be done by each day is counted another way.
#[test]
fn derived_nothing_is_worth_more_at_a_milestone_of_a_large_tree() {
    let mut draws = Draws(6);
    for round in 0..40 {
        let count = 65 + draws.below(336);
        let mut tasks = vec![Thing { brings: 0, takes: 3, needs: vec![] }];
        for place in 1..count {
            // Long ways, that bring something at their end alone.
            let need = if draws.below(40) > 0 { place - 1 } else { draws.below(place) };
            let brings = if draws.below(20) == 0 { draws.amount(1_000) } else { 0 };
            tasks.push(Thing { brings, takes: 1 + draws.amount(9), needs: vec![need] });
        }
        let most = most_by_each_day(&tasks);
        for Milestone { day, worth, .. } in milestones(&tasks).unwrap() {
            assert_eq!(worth, most[usize::try_from(day).unwrap()], "round {round}, day {day}");
        }
    }
}

/// The most that is done by each day, in a tree where each task needs one that comes before it in the list. The tree is walked from its last
/// branch to its first: a task is done, and what comes after it may be, or it is not, and nothing of its branch is.
fn most_by_each_day(tasks: &[Thing]) -> Vec<i64> {
    let mut branches = vec![Vec::new(); tasks.len()];
    for (place, task) in tasks.iter().enumerate() {
        task.needs.iter().for_each(|&need| branches[need].push(place));
    }
    let (mut walk, mut to_visit) = (Vec::new(), vec![0]);
    while let Some(place) = to_visit.pop() {
        walk.push(place);
        to_visit.extend(&branches[place]);
    }
    let days = usize::try_from(tasks.iter().map(|task| task.takes).sum::<i64>()).unwrap();
    let mut branch_length = vec![1; tasks.len()];
    let mut most = vec![vec![0; days + 1]; walk.len() + 1];
    for (step, &place) in walk.iter().enumerate().rev() {
        let length: usize = branches[place].iter().map(|&branch| branch_length[branch]).sum();
        branch_length[place] = 1 + length;
        let takes = usize::try_from(tasks[place].takes).unwrap();
        for day in 0..=days {
            let without = most[step + branch_length[place]][day];
            let with =
                day.checked_sub(takes).map(|left| most[step + 1][left] + tasks[place].brings);
            most[step][day] = without.max(with.unwrap_or(0));
        }
    }
    most.swap_remove(0)
}

/// Bytes of films, cents of a large project: more than the crate takes, which counts for transactions.
#[test]
fn passing_very_large_numbers_have_the_same_order_as_small_ones() {
    let mut draws = Draws(7);
    for round in 0..100 {
        let small = draws.things(1 + round % 80);
        let mut large = small.clone();
        for thing in &mut large {
            (thing.brings, thing.takes) = (thing.brings << 30, thing.takes << 35);
        }
        let larger = |(days, worth): (i64, i64)| (days << 35, worth << 30);
        let expected: Vec<_> = numbers(&small).into_iter().map(larger).collect();
        assert_eq!(numbers(&large), expected, "round {round}");
    }
}

fn numbers(things: &[Thing]) -> Vec<(i64, i64)> {
    // As `corners`, where the products of such numbers have no room.
    let mut corners: Vec<(i64, i64, f64)> = Vec::new();
    for Milestone { day, worth, .. } in milestones(things).unwrap() {
        let (before_day, before_worth) = corners.last().map_or((0, 0), |last| (last.0, last.1));
        let rate = (worth - before_worth) as f64 / (day - before_day) as f64;
        corners.pop_if(|last| (last.2 - rate).abs() <= last.2.abs() * 1e-9);
        corners.push((day, worth, rate));
    }
    corners.into_iter().map(|(day, worth, _)| (day, worth)).collect()
}

#[test]
fn derived_what_is_chosen_fits_and_has_all_that_it_needs() {
    let mut draws = Draws(4);
    for round in 0..200 {
        let things = draws.things(1 + round % 12);
        let room = draws.amount(60);
        let chosen = best_that_fit(&things, room).unwrap();
        assert_is_possible(&things, &chosen, "chosen");
        let takes: i64 = chosen.iter().map(|&place| things[place].takes).sum();
        assert!(takes <= room);
        // Nothing that brings something, with all that it lacks, would still fit.
        for (place, thing) in things.iter().enumerate() {
            let is_ready = thing.needs.iter().all(|need| chosen.contains(need));
            let is_left = !chosen.contains(&place) && thing.brings > 0 && is_ready;
            assert!(!is_left || takes + thing.takes > room, "round {round}: {place}");
        }
    }
}

#[test]
fn inverse_the_groups_go_down() {
    let things = Draws(5).things(200);
    let groups = best_order(&things).unwrap();
    let rates: Vec<f64> =
        groups.iter().map(|group| group.brings as f64 / group.takes as f64).collect();
    assert!(rates.is_sorted_by(|before, after| before >= after), "{rates:?}");
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first = one_piece::first_piece_of(|| {
        command::answer(|_| Err("prices.csv: line 7 has no price".into()))
    });
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}
