use order::Thing;
use soonest::{Soonest, seconds_lost, soonest_within};

use super::*;

const TITLES: &str = "step,failures,seconds,needs\n";
const STEPS: &str = "build,45,180,
browser tests,40,600,build
unit tests,80,90,build
licences,4,6,
format,30,4,
";

fn read(steps: &str) -> List {
    List::from_text(&format!("{TITLES}{steps}")).unwrap()
}

/// The soonest order, and nobody has to guess whether it is.
fn certain(steps: &[Thing]) -> Vec<usize> {
    let Soonest { steps, is_certain } = soonest_first(steps).unwrap();
    assert!(is_certain);
    steps
}

/// Numbers that look random, and are the same at each run.
struct Draws(u64);

impl Draws {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
        (self.0 >> 33) as usize % limit
    }

    /// Each step needs each of those before it `links` times out of a hundred.
    fn steps(&mut self, count: usize, links: usize) -> Vec<Thing> {
        let mut amount = |limit| i64::try_from(self.below(limit)).unwrap();
        let numbers: Vec<(i64, i64)> = (0..count).map(|_| (amount(100), 1 + amount(12))).collect();
        let step_at = |(place, (brings, takes))| {
            let needs = (0..place).filter(|_| self.below(100) < links).collect();
            Thing { brings, takes, needs }
        };
        (0..).zip(numbers).map(step_at).collect()
    }
}

/// Every order where each step comes after those that it needs.
fn every_order(steps: &[Thing], start: &[usize], found: &mut Vec<Vec<usize>>) {
    if start.len() == steps.len() {
        found.push(start.to_vec());
    }
    for (place, step) in steps.iter().enumerate() {
        if !start.contains(&place) && step.needs.iter().all(|need| start.contains(need)) {
            every_order(steps, &[start, &[place]].concat(), found);
        }
    }
}

#[test]
fn passing_what_breaks_often_and_runs_fast_goes_first() {
    let steps = read(STEPS);
    let order = certain(&steps.things);
    let expected = ["format", "licences", "build", "unit tests", "browser tests"];
    assert_eq!(steps.names_of(&order), expected);
}

/// `checkout`, that every other step needs, links them all.
#[test]
fn passing_a_step_that_a_hundred_others_need_stops_nothing() {
    let after: String = (0..100).map(|n| format!("test {n},{n},10,checkout\n")).collect();
    let steps = read(&format!("{after}checkout,0,5,\n"));
    let order = certain(&steps.things);
    assert_eq!(steps.names_of(&order[..3]), ["checkout", "test 99", "test 98"]);
    assert_eq!(order.len(), 101);
}

#[test]
fn breaking_a_list_that_makes_no_sense_is_refused_in_words() {
    let words = run(&[]).unwrap_err().to_string();
    assert_eq!(words, "usage: fail-fast <steps.csv>");
    let empty = std::env::temp_dir().join(format!("fail-fast-{}.csv", std::process::id()));
    std::fs::write(&empty, TITLES).unwrap();
    let words = run(&[empty.clone().into()]).unwrap_err().to_string();
    std::fs::remove_file(&empty).unwrap();
    assert_eq!(words, format!("{}: there is no step", empty.display()));
    for (before, line) in [("", 2), ("checkout,1,1,\n", 3)] {
        let circle = read(&format!("{before}build,1,1,package\npackage,1,1,build\n"));
        let error = soonest_first(&circle.things).unwrap_err();
        let words =
            format!("line {line}: none can come first: `build` needs `package` needs `build`");
        assert_eq!(circle.in_words(&error), words);
    }
}

#[test]
fn neutral_a_step_that_never_fails_is_kept() {
    let steps = read("package,0,40,\nlint,9,60,\n").things;
    assert_eq!(certain(&steps), [1, 0]);
    assert_eq!(seconds_to_a_failure(&steps[..1], &[0]), None);
}

#[test]
fn inverse_the_order_upside_down_is_never_better() {
    let steps = read("a,3,10,\nb,9,20,\nc,1,5,\nd,2,40,\n").things;
    let best = certain(&steps);
    let upside_down: Vec<usize> = best.iter().rev().copied().collect();
    assert!(seconds_to_a_failure(&steps, &best) < seconds_to_a_failure(&steps, &upside_down));
}

/// Against every order there is, tried one by one.
#[test]
fn derived_no_other_order_shows_a_failure_sooner() {
    let steps = read(STEPS).things;
    let mut orders = Vec::new();
    every_order(&steps, &[], &mut orders);
    assert_eq!(orders.len(), 40);
    let mut draws = Draws(1);
    let lists = (0..600).map(|round| draws.steps(2 + round % 6, [5, 20, 45][round % 3]));
    for steps in [steps].into_iter().chain(lists) {
        let mut orders = Vec::new();
        every_order(&steps, &[], &mut orders);
        let soonest = orders.iter().map(|order| seconds_lost(&steps, order)).min().unwrap();
        assert_eq!(seconds_lost(&steps, &certain(&steps)), soonest, "{steps:?}");
    }
}

/// Six steps in one group: `best_order` alone says 27 seconds, since `c` and `e` can wait behind `f`, and `f` behind nothing.
#[test]
fn passing_the_order_inside_a_group_is_the_soonest_too() {
    let steps = read("a,5,8,\nb,39,8,\nc,13,3,a\nd,13,12,\ne,28,5,c\nf,44,7,a;b;d\n");
    let order = certain(&steps.things);
    assert_eq!(steps.names_of(&order).concat(), "bacedf");
    assert_eq!(seconds_to_a_failure(&steps.things, &order), Some(25));
}

/// Sixty steps, more than most builds have, and each needs three others.
#[test]
fn passing_a_large_build_has_an_order_that_is_certain() {
    for seed in 0..5 {
        let steps = Draws(seed).steps(60, 10);
        let order = certain(&steps);
        let groups = crate::order::best_order(&steps).unwrap();
        let before: Vec<usize> = groups.into_iter().flat_map(|group| group.members).collect();
        assert!(seconds_lost(&steps, &order) <= seconds_lost(&steps, &before));
    }
}

/// A long preparation, then three rows of a hundred steps where only the last one ever fails: 301 steps to look into at once, more than the crate puts
/// in order. The row that fails the most goes first.
#[test]
fn passing_more_than_64_steps_that_hang_together_have_an_order_that_is_certain() {
    let mut steps = vec![Thing { brings: 0, takes: 1_000, needs: vec![] }];
    let mut rows = Vec::new();
    for failures in [50, 90, 70] {
        let start = steps.len();
        for place in start..start + 100 {
            let (last, need) = (place == start + 99, if place == start { 0 } else { place - 1 });
            let brings = if last { failures } else { 0 };
            steps.push(Thing { brings, takes: 1, needs: vec![need] });
        }
        rows.push((failures, start..start + 100));
    }
    rows.sort_by_key(|(failures, _)| std::cmp::Reverse(*failures));
    let expected: Vec<usize> =
        [0].into_iter().chain(rows.into_iter().flat_map(|row| row.1)).collect();
    assert_eq!(certain(&steps), expected);
}

/// Each step needs the one before it: a long build where there is nothing to choose.
#[test]
fn passing_a_long_row_of_steps_has_one_order_and_it_is_certain() {
    let step_at = |place: usize| Thing {
        brings: i64::from(place == 999),
        takes: 1,
        needs: place.checked_sub(1).into_iter().collect(),
    };
    let steps: Vec<Thing> = (0..1_000).map(step_at).collect();
    assert!(certain(&steps).into_iter().eq(0..1_000));
}

/// The search calls itself, once more for each step here: the only one that fails needs all the others. The first thread of a program has one
/// megabyte of stack on Windows, and eight elsewhere.
#[test]
fn derived_a_long_build_needs_little_of_the_stack() {
    let mut steps = Draws(12).steps(700, 0);
    for step in &mut steps {
        step.brings = 0;
    }
    steps.push(Thing { brings: 1, takes: 1, needs: (0..700).collect() });
    // Without optimisation, a program takes much more.
    let stack_bytes = if cfg!(debug_assertions) { 1024 * 1024 } else { 256 * 1024 };
    let search = std::thread::Builder::new().stack_size(stack_bytes);
    let order = search.spawn(move || soonest_within(2_000_000, &steps).unwrap().steps).unwrap();
    assert_eq!(order.join().unwrap().last(), Some(&700));
}

/// Two hundred steps that all hang together: the search stops, and it says that its order may not be the best.
#[test]
fn breaking_too_many_steps_to_try_are_not_said_to_be_certain() {
    let steps = Draws(7).steps(200, 5);
    let Soonest { steps: order, is_certain } = soonest_within(300_000, &steps).unwrap();
    assert!(!is_certain);
    let is_after_its_needs = |place: usize| {
        let before = &order[..place];
        steps[order[place]].needs.iter().all(|need| before.contains(need))
    };
    assert!(order.len() == 200 && (0..200).all(is_after_its_needs));
}
