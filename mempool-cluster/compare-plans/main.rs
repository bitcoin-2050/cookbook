//! Compares two plans for the same team: which one is worth more, and from which day.
//!
//! `compare-plans <a.csv> <b.csv>`: in each, under a line of titles, each line is `task,worth,days,needs`

use std::cmp::Ordering;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod compare;
#[path = "../shared/list.rs"]
mod list;
#[path = "../shared/order.rs"]
mod order;

use compare::{Finished, day_by_day, leaders};
use list::List;

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let [first, second] = arguments else {
        return Err("usage: compare-plans <a.csv> <b.csv>".into());
    };
    let (plan_of_first, plan_of_second) = (read(first)?, read(second)?);
    let (first, second) = (first.display(), second.display());

    let mut lines = Vec::new();
    for (name, plan) in [(&first, &plan_of_first), (&second, &plan_of_second)] {
        let last = plan.last().ok_or_else(|| format!("{name}: there is no task"))?;
        lines.push(format!("{name}: worth {} on day {}, when all is done", last.worth, last.day));
    }
    for (day, ahead) in leaders(&plan_of_first, &plan_of_second) {
        lines.push(match ahead {
            Ordering::Greater => format!("from day {day}, {first} is ahead"),
            Ordering::Less => format!("from day {day}, {second} is ahead"),
            Ordering::Equal => format!("from day {day}, they are worth the same"),
        });
    }
    Ok(lines.join("\n"))
}

fn read(path: &OsStr) -> Result<Vec<Finished>, String> {
    let list = List::read(Path::new(path))?;
    day_by_day(&list.things).map_err(|error| list.in_words(&error))
}

#[cfg(test)]
mod tests;
