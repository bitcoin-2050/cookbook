//! When each task is done, and what the project is worth from then on.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::num::NonZeroUsize;

use crate::order::{NoOrder, Thing, best_order};

/// A good day to stop: nothing else that you could have done by then would be worth more.
#[derive(Debug, PartialEq, Eq)]
pub struct Milestone {
    pub day: i64,
    pub worth: i64,
    /// Their places in the list, in the order to do them.
    pub tasks: Vec<usize>,
}

pub fn milestones(tasks: &[Thing]) -> Result<Vec<Milestone>, NoOrder> {
    let (mut day, mut worth) = (0, 0);
    let mut milestones = Vec::new();
    for group in best_order(tasks)? {
        day += group.takes;
        worth += group.brings;
        milestones.push(Milestone { day, worth, tasks: group.members });
    }
    Ok(milestones)
}

/// What one person does, from one day to another.
#[derive(Debug, PartialEq, Eq)]
pub struct Turn {
    pub person: usize,
    pub task: usize,
    pub start: i64,
    pub end: i64,
}

/// The same order for several people: whoever is free takes the first task whose needs are finished. Without anybody, nothing would ever be done, and the
/// answer would be an empty plan that ends on the first day.
pub fn shared_out(tasks: &[Thing], people: NonZeroUsize) -> Result<Vec<Turn>, NoOrder> {
    let mut waiting: Vec<usize> =
        best_order(tasks)?.into_iter().flat_map(|group| group.members).collect();
    let mut finished_on: Vec<Option<i64>> = vec![None; tasks.len()];
    let mut free_on = vec![0; people.get()];
    let mut turns = Vec::new();
    while let Some((person, &today)) = free_on.iter().enumerate().min_by_key(|(_, day)| **day) {
        if waiting.is_empty() {
            break;
        }
        // The day when all that a task needs is there, if somebody has started all of it.
        let ready_on = |task: usize| {
            tasks[task].needs.iter().try_fold(0, |day, &need| Some(day.max(finished_on[need]?)))
        };
        let next = waiting.iter().position(|&task| ready_on(task).is_some_and(|day| day <= today));
        if let Some(next) = next {
            let task = waiting.remove(next);
            let end = today + tasks[task].takes;
            finished_on[task] = Some(end);
            free_on[person] = end;
            turns.push(Turn { person, task, start: today, end });
        } else {
            // Nothing can start today: this person waits for the next task to be finished.
            let next_end = finished_on.iter().flatten().filter(|&&end| end > today).min();
            free_on[person] = next_end.copied().unwrap_or(today + 1);
        }
    }
    Ok(turns)
}
