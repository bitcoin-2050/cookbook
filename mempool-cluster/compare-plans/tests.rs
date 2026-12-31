use compare::worth_on;

use super::*;

const TITLES: &str = "task,worth,days,needs\n";

fn plan(tasks: &str) -> Vec<Finished> {
    day_by_day(&List::from_text(&format!("{TITLES}{tasks}")).unwrap().things).unwrap()
}

/// Slow to start, and far ahead at the end.
fn platform() -> Vec<Finished> {
    plan("platform,0,20,\ncheckout,120,6,platform\n")
}

fn small_steps() -> Vec<Finished> {
    plan("gift cards,20,5,\nfaster pages,30,4,\n")
}

/// The words of a refusal, for a plan compared with itself.
fn refusal(test: &str, table: &str) -> String {
    let path = std::env::temp_dir().join(format!("compare-plans-{}-{test}", std::process::id()));
    std::fs::write(&path, table).unwrap();
    let error = run(&[path.clone().into(), path.clone().into()]).unwrap_err().to_string();
    std::fs::remove_file(&path).unwrap();
    error.strip_prefix(&format!("{}: ", path.display())).unwrap().to_owned()
}

#[test]
fn passing_the_lead_changes_on_the_day_that_the_work_is_finished() {
    let leaders = leaders(&platform(), &small_steps());
    assert_eq!(leaders, [(4, Ordering::Less), (26, Ordering::Greater)]);
}

#[test]
fn breaking_a_plan_that_makes_no_sense_is_refused_with_its_name() {
    assert_eq!(refusal("empty", TITLES), "there is no task");
    let circle = format!("{TITLES}checkout,120,6,platform\nplatform,0,20,checkout");
    let words = "line 2: none can come first: `checkout` needs `platform` needs `checkout`";
    assert_eq!(refusal("circle", &circle), words);
    let words = run(&["plan-a.csv".into()]).unwrap_err().to_string();
    assert_eq!(words, "usage: compare-plans <a.csv> <b.csv>");
}

#[test]
fn neutral_the_order_of_the_file_changes_nothing() {
    assert_eq!(plan("faster pages,30,4,\ngift cards,20,5,\n"), small_steps());
    assert_eq!(leaders(&small_steps(), &small_steps()), [(4, Ordering::Equal)]);
}

#[test]
fn inverse_the_plans_exchanged_exchange_the_leaders() {
    let forward = leaders(&platform(), &small_steps());
    let backward = leaders(&small_steps(), &platform());
    let exchanged: Vec<_> = backward.iter().map(|(day, ahead)| (*day, ahead.reverse())).collect();
    assert_eq!(forward, exchanged);
}

#[test]
fn derived_the_leader_said_is_ahead_on_every_day_until_the_next() {
    let (first, second) = (platform(), small_steps());
    let leaders = leaders(&first, &second);
    for day in 0..40 {
        let said = leaders.iter().rev().find(|(from, _)| *from <= day);
        let said = said.map_or(Ordering::Equal, |(_, ahead)| *ahead);
        assert_eq!(said, worth_on(day, &first).cmp(&worth_on(day, &second)), "day {day}");
    }
}
