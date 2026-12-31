//! A queue of jobs that need one another, for workers on any computer that ask what to do next: the job worth the most for its time goes
//! first, and those that it needs before it.
//!
//! `job-queue new-keys <name>`: once for the queue, once for each person or computer
//! `job-queue serve <address> <secret key> <folder of those who may ask> <journal> <who may send jobs, office,ana> [--from-anywhere]`
//! `job-queue ask <address> <secret key> <public key of the queue> <question>`: `next`, `done <name>`, `again <name>` or `list`, and for those who
//! may send jobs, `add <name> <worth> <seconds> [<need>…]` or `cancel <name>`
//! `job-queue`: a queue, a worker, and somebody on the way who tries everything

use std::error::Error;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../shared/command_line.rs"]
mod command_line;
mod demonstration;
#[path = "../shared/listen.rs"]
mod listen;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
use listen::listen;

mod journal;
#[path = "../../mempool-cluster/shared/order.rs"]
mod order;
mod queue;
mod service;
use service::{House, PURPOSE, Service, ask};

fn main() -> ExitCode {
    command_line::ended("job-queue", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        [] => Ok(writeln!(command_line::screen(), "{}", demonstration::run()?.join("\n"))?),
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            writeln!(command_line::screen(), "{name}.secret: keep it here")?;
            let digits = fingerprint(&person.key);
            Ok(writeln!(command_line::screen(), "{name}.public: for the other end, {digits}")?)
        }
        ["serve", address, secret, people, journal, senders, option @ ..] if option.len() < 2 => {
            let senders = senders_among(Path::new(people), senders)?;
            let people = PeopleInFolder::new(Path::new(people))?;
            let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, people)?;
            let service = Service::open(Path::new(journal), &senders)?;
            let listener = listen(address, option.first().copied())?;
            writeln!(command_line::screen(), "waiting for calls on {}", listener.local_addr()?)?;
            Ok(answer_everybody(&listener, door, service, |refusal| drop(writeln!(io::stderr(), "{refusal}")))?)
        }
        ["ask", address, secret, queue, question @ ..] if !question.is_empty() => {
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let queue = read_person(Path::new(queue))?;
            let answer = ask(address, &caller, &queue, &question.join(" "))?;
            Ok(writeln!(command_line::screen(), "{answer}")?)
        }
        _ => Err(
            "usage: job-queue new-keys <name> | serve <address> <secret key> <people> <journal> <senders> \
                  | ask <address> <secret key> <public key> <question>"
                .into(),
        ),
    }
}

/// `office,ana`: each must have a key among the people, or a letter too many would leave somebody without their right.
fn senders_among<'names>(people: &Path, names: &'names str) -> Result<Vec<&'names str>, String> {
    let names: Vec<&str> = names.split(',').collect();
    for name in &names {
        read_person(people.join(format!("{name}.public")))
            .map_err(|error| format!("{name} may send jobs, and has no key here: {error}"))?;
    }
    Ok(names)
}

/// Answers for ever. `say` hears of those who are not let in, or sent away.
fn answer_everybody(
    listener: &TcpListener,
    door: Door,
    service: Service,
    say: impl Fn(String) + Send + Sync + 'static,
) -> std::io::Result<()> {
    let (door, start) = (Arc::new(door), Instant::now());
    let clock = move || start.elapsed().as_secs();
    let house = House::new(Arc::clone(&door), service);
    serve(listener, &door, move |address, caller| match caller {
        Ok(peer) => {
            let told = |words: &str| say(format!("{address}: {words}"));
            if let Err(error) = house.converse(peer, clock, told) {
                writeln!(io::stderr(), "job-queue: the journal cannot be written: {error}").ok(); // nobody may be there to read it
                std::process::exit(1); // what was noted is on the disk: the next start goes on from there
            }
        }
        Err(refusal) => say(format!("{address}: {refusal}")),
    })
}

#[cfg(test)]
mod tests;
