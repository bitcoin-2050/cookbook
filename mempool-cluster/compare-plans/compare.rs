//! Two plans for the same team: which one is worth more, and from which day.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cmp::Ordering;

use crate::order::{NoOrder, Thing, best_order};

/// What a plan is worth from this day on, until the next task is finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finished {
    pub day: i64,
    pub worth: i64,
}

/// The plan day by day, once its tasks are in their best order: neither of the two loses because its list was badly sorted.
pub fn day_by_day(tasks: &[Thing]) -> Result<Vec<Finished>, NoOrder> {
    let (mut day, mut worth) = (0, 0);
    let mut finished = Vec::new();
    for task in best_order(tasks)?.into_iter().flat_map(|group| group.members) {
        // A task counts on the day it is finished, and not before.
        day += tasks[task].takes;
        worth += tasks[task].brings;
        finished.push(Finished { day, worth });
    }
    Ok(finished)
}

/// The days when the lead changes, with how the first plan compares to the second from then on.
pub fn leaders(first: &[Finished], second: &[Finished]) -> Vec<(i64, Ordering)> {
    let mut days: Vec<i64> = first.iter().chain(second).map(|finished| finished.day).collect();
    days.sort_unstable();
    let compared = |day| (day, worth_on(day, first).cmp(&worth_on(day, second)));
    let mut leaders: Vec<(i64, Ordering)> = days.into_iter().map(compared).collect();
    leaders.dedup_by_key(|(_, ahead)| *ahead);
    leaders
}

pub fn worth_on(day: i64, plan: &[Finished]) -> i64 {
    plan.iter().rev().find(|finished| finished.day <= day).map_or(0, |finished| finished.worth)
}
