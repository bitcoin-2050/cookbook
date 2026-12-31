//! The steps of a build in the order that shows a failure the soonest.
//!
//! `best_order` gives groups, and one of the soonest orders takes them one after the other, each as a whole (Sidney, 1975). It does not say how to go
//! about inside a group: a step that breaks often may wait there behind another that could come later. So one of those that wait for nothing goes first,
//! each in turn, and what is left falls in groups again.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;

use crate::order::{NoOrder, Thing, best_order};

/// How many steps are looked at in all, each as many times as it is. This is far more than a build needs, and takes a few seconds.
const MOST_LOOKS: usize = 3_000_000;
/// How many choices are open at once, one inside the other. Each takes some memory of the stack, which has little.
const MOST_DEPTH: usize = 150;

#[derive(Debug, PartialEq, Eq)]
pub struct Soonest {
    /// Their places in the list. Every step has its place.
    pub steps: Vec<usize>,
    /// Whether no other order shows a failure sooner. When there are too many of them to try, this one is good, and nobody knows whether it is
    /// the best.
    pub is_certain: bool,
}

/// What breaks often and runs fast goes first, after what it needs. Here a step brings the failures that it catches, and takes seconds.
pub fn soonest_first(steps: &[Thing]) -> Result<Soonest, NoOrder> {
    soonest_within(MOST_LOOKS, steps)
}

pub(crate) fn soonest_within(looks_left: usize, steps: &[Thing]) -> Result<Soonest, NoOrder> {
    let mut search =
        Search { steps, known: HashMap::new(), looks_left, depth: 0, is_certain: true };
    best_order(steps)?; // what has no order is refused here, with the places of this list
    let every_step: Vec<usize> = (0..steps.len()).collect();
    let order = search.order_of(&every_step)?;
    Ok(Soonest { steps: order, is_certain: search.is_certain })
}

struct Search<'steps> {
    steps: &'steps [Thing],
    /// The best order of each group that was looked into: many ways lead to the same one.
    known: HashMap<Vec<usize>, Vec<usize>>,
    looks_left: usize,
    depth: usize,
    is_certain: bool,
}

impl Search<'_> {
    /// The best order of these steps, when all that they need besides is behind them.
    fn order_of(&mut self, left: &[usize]) -> Result<Vec<usize>, NoOrder> {
        // Many steps that hang together take longer to put in order.
        let looks = left.len() * (1 + left.len() / 200);
        self.looks_left = self.looks_left.saturating_sub(looks);
        let mut order = Vec::new();
        for group in best_order(&self.list_of(left))? {
            order.extend(self.order_inside(&among(left, &group.members))?);
        }
        Ok(order)
    }

    fn order_inside(&mut self, group: &[usize]) -> Result<Vec<usize>, NoOrder> {
        let list = self.list_of(group);
        // The checkout, that all the others need, goes first: there is no choice.
        let (first, rest) = without_a_choice(&list);
        if !first.is_empty() {
            let after = self.order_of(&among(group, &rest))?;
            return Ok([among(group, &first), after].concat());
        }
        let mut name = group.to_vec();
        name.sort_unstable();
        if let Some(order) = self.known.get(&name) {
            return Ok(order.clone());
        }
        let mut best = (seconds_lost(self.steps, group), group.to_vec());
        self.depth += 1;
        for first in ready(&list).map(|place| group[place]) {
            if self.looks_left == 0 || self.depth > MOST_DEPTH {
                self.is_certain = false;
                break;
            }
            let rest: Vec<usize> = group.iter().copied().filter(|step| *step != first).collect();
            let order = [vec![first], self.order_of(&rest)?].concat();
            best = best.min((seconds_lost(self.steps, &order), order));
        }
        self.depth -= 1;
        self.known.insert(name, best.1.clone());
        Ok(best.1)
    }

    /// These steps alone, when all that they need besides is behind them.
    fn list_of(&self, steps: &[usize]) -> Vec<Thing> {
        let place_of: HashMap<usize, usize> = steps.iter().copied().zip(0..).collect();
        let alone = |&step: &usize| {
            let Thing { brings, takes, needs } = &self.steps[step];
            let needs = needs.iter().filter_map(|need| place_of.get(need).copied()).collect();
            Thing { brings: *brings, takes: *takes, needs }
        };
        steps.iter().map(alone).collect()
    }
}

/// What these places of a list of steps stand for.
fn among(steps: &[usize], places: &[usize]) -> Vec<usize> {
    places.iter().map(|&place| steps[place]).collect()
}

/// Those that wait for none of the others.
fn ready(list: &[Thing]) -> impl Iterator<Item = usize> + '_ {
    (0..list.len()).filter(|&place| list[place].needs.is_empty())
}

/// The steps that start any order, as long as a single one is ready, and those that are left.
fn without_a_choice(list: &[Thing]) -> (Vec<usize>, Vec<usize>) {
    let mut waits_for: Vec<usize> = list.iter().map(|step| step.needs.len()).collect();
    let mut needed_by = vec![Vec::new(); list.len()];
    for (place, step) in list.iter().enumerate() {
        step.needs.iter().for_each(|&need| needed_by[need].push(place));
    }
    let mut ready: Vec<usize> = ready(list).collect();
    let mut is_first = vec![false; list.len()];
    let mut first = Vec::new();
    while let [only] = ready[..] {
        first.push(only);
        is_first[only] = true;
        ready.clear();
        for &next in &needed_by[only] {
            waits_for[next] -= 1;
            if waits_for[next] == 0 {
                ready.push(next);
            }
        }
    }
    let left = (0..list.len()).filter(|&place| !is_first[place]).collect();
    (first, left)
}

/// How long a build that fails runs before it says so, on average. `None` when none ever fails.
pub fn seconds_to_a_failure(steps: &[Thing], order: &[usize]) -> Option<i128> {
    let failures: i64 = order.iter().map(|&step| steps[step].brings).sum();
    seconds_lost(steps, order).checked_div(i128::from(failures))
}

/// The seconds until each failure, all together.
pub fn seconds_lost(steps: &[Thing], order: &[usize]) -> i128 {
    let (mut clock, mut seconds_lost) = (0, 0);
    for &step in order {
        clock += i128::from(steps[step].takes);
        seconds_lost += clock * i128::from(steps[step].brings);
    }
    seconds_lost
}
