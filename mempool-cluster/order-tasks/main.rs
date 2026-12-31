//! Puts the tasks of a project in the order that brings the most, the soonest, when some need others.
//!
//! `order-tasks <tasks.csv>`: under a line of titles, each line is `task,worth,days,needs`, with `;` between several needs
//! `order-tasks <tasks.csv> <people>`: who does what, and when

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::num::NonZeroUsize;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/list.rs"]
mod list;
#[path = "../shared/order.rs"]
mod order;
mod plan;

use list::List;
use plan::{milestones, shared_out};

const MOST_PEOPLE: usize = 100;

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    match arguments {
        [path] => in_order(&tasks_in(path)?),
        [path, people] => {
            let people = people.to_str().and_then(|people| people.parse::<NonZeroUsize>().ok());
            let people = people.filter(|count| count.get() <= MOST_PEOPLE);
            let people = people.ok_or(format!("people: a number from 1 to {MOST_PEOPLE}"))?;
            shared(&tasks_in(path)?, people)
        }
        _ => Err("usage: order-tasks <tasks.csv> [people]".into()),
    }
}

fn tasks_in(path: &OsStr) -> Result<List, String> {
    let list = List::read(Path::new(path))?;
    if list.things.is_empty() {
        return Err(format!("{}: there is no task to do", path.display()));
    }
    Ok(list)
}

fn in_order(list: &List) -> Result<String, Box<dyn Error>> {
    let mut lines = Vec::new();
    for milestone in milestones(&list.things).map_err(|error| list.in_words(&error))? {
        let tasks = list.names_of(&milestone.tasks).join(", ");
        lines.push(format!("day {:>3}, worth {:>4}: {tasks}", milestone.day, milestone.worth));
    }
    Ok(lines.join("\n"))
}

fn shared(list: &List, people: NonZeroUsize) -> Result<String, Box<dyn Error>> {
    let mut lines = Vec::new();
    for turn in shared_out(&list.things, people).map_err(|error| list.in_words(&error))? {
        let (person, task) = (turn.person + 1, &list.names[turn.task]);
        lines.push(format!("day {:>3} to {:>3}, person {person}: {task}", turn.start, turn.end));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests;
