//! Puts the steps of a build in the order that shows a failure the soonest: what breaks often and runs fast goes first.
//!
//! `fail-fast <steps.csv>`: under a line of titles, each line is `step,failures,seconds,needs`, in the order of today. The failures
//! are counted over the same number of runs for all.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/list.rs"]
mod list;
#[path = "../shared/order.rs"]
mod order;
mod soonest;

use list::List;
use soonest::{seconds_to_a_failure, soonest_first};

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let [path] = arguments else { return Err("usage: fail-fast <steps.csv>".into()) };
    let steps = List::read(Path::new(path))?;
    if steps.things.is_empty() {
        return Err(format!("{}: there is no step", path.display()).into());
    }
    let best = soonest_first(&steps.things).map_err(|error| steps.in_words(&error))?;

    if !best.is_certain {
        // Not among the steps, which another program may read.
        eprintln!(
            "too many steps hang together to try every order: this one is good, and another may be a little sooner"
        );
    }
    let mut lines: Vec<String> =
        steps.names_of(&best.steps).into_iter().map(str::to_owned).collect();
    let today: Vec<usize> = (0..steps.things.len()).collect();
    let average = |order: &[usize]| seconds_to_a_failure(&steps.things, order);
    if let (Some(before), Some(after)) = (average(&today), average(&best.steps)) {
        lines.push(format!("a failure shows after {after} seconds, instead of {before}"));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests;
