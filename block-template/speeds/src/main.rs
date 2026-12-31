//! The jobs of a file, sent one by one to the queue of `job-queue`, then given and done one by one: the queue alone, without the network nor the disk.
//!
//! `block-template-speeds <file>`: a job a line, `name worth seconds [need]…`

use std::error::Error;
use std::fs;
use std::process::ExitCode;

#[path = "../../../mempool-cluster/shared/order.rs"]
mod order;
#[path = "../../job-queue/queue.rs"]
mod queue;
use queue::Queue;

const USAGE: &str = "usage: block-template-speeds <file of jobs>";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match run(&words) {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("block-template-speeds: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[String]) -> Result<String, Box<dyn Error>> {
    let [file] = words else { return Err(USAGE.into()) };
    let jobs = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    let order = order_of(&jobs)?;
    let (first, last) = (order.first().ok_or("no job")?, order.last().ok_or("no job")?);
    Ok(format!("{} jobs, from {first} to {last}", order.len()))
}

/// The names of the jobs, as one worker does them.
fn order_of(jobs: &str) -> Result<Vec<String>, String> {
    let mut queue = Queue::new();
    for job in jobs.lines() {
        queue.add(job, "office")?;
    }
    let mut order = Vec::new();
    while let Some(name) = queue.next("ana", 0)? {
        queue.finish(&name, "ana")?;
        order.push(name);
    }
    Ok(order)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: &str = "export 1 60\ninvoices 90 30 export\nmail 5 10\n";

    #[test]
    fn passing_every_job_is_done_in_the_order_of_the_queue() {
        assert_eq!(order_of(NIGHT).unwrap(), ["export", "invoices", "mail"]);
    }

    #[test]
    fn breaking_a_file_that_holds_something_else_is_told() {
        assert_eq!(order_of("export").unwrap_err(), "a name, a worth and seconds are expected");
        assert_eq!(run(&[]).unwrap_err().to_string(), USAGE);
    }

    #[test]
    fn neutral_an_empty_file_has_no_order() {
        assert_eq!(order_of("").unwrap(), [""; 0]);
    }

    #[test]
    fn inverse_whatever_the_order_of_the_file_a_need_comes_first() {
        let turned = "mail 5 10\nexport 1 60\ninvoices 90 30 export\n";
        assert_eq!(order_of(turned).unwrap(), order_of(NIGHT).unwrap());
    }

    #[test]
    fn derived_no_job_is_done_twice_nor_forgotten() {
        let jobs: String = (0..500).map(|number| format!("page-{number} {number} 3\n")).collect();
        let mut names = order_of(&jobs).unwrap();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 500);
    }
}
