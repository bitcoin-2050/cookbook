//! Lets each ticket in once, whatever the number of doors. The recipe is in `hall.rs` and `doors.rs`.
//!
//! `ticket-doors`: an evening in a few seconds, with somebody who attacks the Wi-Fi
//! `ticket-doors new-keys <name>`: once for the hall, and once for each door
//! `ticket-doors serve <address> <secret key> <folder of the doors> <folder of those inside> <file of tickets>`: the hall
//! `ticket-doors scan <address> <secret key> <public key of the hall> <folder of this door>`: a door. It reads a ticket a line, or
//! `leave <ticket>`, or `list`

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_private_line::{
    CallError, Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
mod doors;
mod hall;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[path = "../shared/things.rs"]
mod things;
use counted::{counted, one_or_many};

use doors::{
    NoAnswer, Order, PURPOSE, Scanner, UNANSWERED, Verdict, answer_door, is_out_of_the_list,
};
use hall::{Hall, KEPT, tickets_in};
use things::{NotOpened, Things};

const USAGE: &str = "usage: ticket-doors [new-keys <name> | serve <address> <secret key> <folder of the doors> <folder of those inside> \
                     <file of tickets> | scan <address> <secret key> <public key of the hall> <folder of this door> | go-back <folder of those inside>]";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => command::say(demonstration::run()?.join("\n")),
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            command::say(format!("{name}.secret: keep it on its computer"))?;
            command::say(format!("{name}.public: {}", fingerprint(&person.key)))
        }
        ["serve", address, secret, doors, inside, tickets] => {
            serve_doors(address, Path::new(secret), Path::new(doors), inside, tickets)
        }
        ["scan", address, secret, hall, unanswered] => {
            let (caller, hall) = (
                Caller::new(PURPOSE, OwnKey::from_file(Path::new(secret))?),
                read_person(Path::new(hall))?,
            );
            let unanswered = Things::open_or_make(Path::new(unanswered), UNANSWERED)
                .map_err(|error| what_to_do_at_the_door(unanswered, &error))?;
            scan_tickets(Scanner::new(address, caller, hall, unanswered))
        }
        ["go-back", inside] => {
            let things = Things::open_before_the_damage(Path::new(inside), KEPT);
            let things = things.map_err(|error| what_to_do(inside, &error))?;
            let count = tickets_in(&things.now()?)?.len();
            command::say(format!("{count} people are inside, as far as this folder knows"))
        }
        _ => Err(USAGE.into()),
    }
}

fn serve_doors(
    address: &str,
    secret: &Path,
    doors: &Path,
    inside: &str,
    tickets: &str,
) -> Result<(), Box<dyn Error>> {
    let sold = fs::read_to_string(tickets).map_err(|error| format!("{tickets}: {error}"))?;
    let hall = Hall::open(Path::new(inside), &sold).map_err(|error| what_to_do(inside, &error))?;
    if hall.ticket_count() == 0 {
        return Err(format!("{tickets}: there is no ticket in it, and nobody would come in").into());
    }
    let list = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(doors)?)?;
    let list = Arc::new(list);
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    let address = listener.local_addr()?;
    command::say(format!(
        "{}, {} inside, waiting for the doors on {address}",
        counted(hall.ticket_count(), "ticket"),
        hall.list()?.len()
    ))?;
    let log = |line: &str| {
        command::say(line).unwrap_or_else(|error| drop(writeln!(io::stderr(), "{line}: {error}")));
    };
    let own_list = Arc::clone(&list);
    Ok(serve(&listener, &list, move |from, line| {
        match line.and_then(|line| answer_door(line, &own_list, &hall, log)) {
            Err(error) if error != CallError::HungUp => log(&format!("{from}: {error}")),
            _ => {}
        }
    })?)
}

/// A scanner of the shops is a keyboard: it types the code of the ticket, then the key Enter.
fn scan_tickets(mut door: Scanner) -> Result<(), Box<dyn Error>> {
    for line in io::stdin().lines() {
        let line = line?;
        let (order, ticket) = match line.trim().split_once(' ') {
            Some(("leave", ticket)) => (Order::Leave, ticket.trim()),
            None if line.trim() == "list" => (Order::List, ""),
            _ => (Order::Enter, line.trim()),
        };
        // An answer that does not come leaves the door closed, and the next person may try.
        command::say(words_for(door.ask(order, ticket)))?;
    }
    Ok(())
}

/// What the screen of the door shows.
fn words_for(answer: Result<Verdict, NoAnswer>) -> String {
    match answer {
        Ok(verdict) if verdict.opens => verdict.text,
        Ok(verdict) => format!("NO, {}", verdict.text),
        Err(error) if is_out_of_the_list(&error) => {
            format!("THIS DOOR IS OFF, go to another one: {error}")
        }
        Err(error) => format!("NO ANSWER, scan it again here: {error}"),
    }
}

fn what_to_do(folder: &str, error: &NotOpened) -> String {
    match error {
        NotOpened::Damaged { lost_steps, .. } => format!(
            "{folder}: a file is damaged or missing, and the last {} cannot be read. Nothing was changed. \
             Run `ticket-doors go-back {folder}`, then start again: the tickets that it has forgotten can enter a second time, so look at \
             who shows them",
            one_or_many(*lost_steps, "entry or exit", "entries and exits")
        ),
        NotOpened::NoWayBack(reason) => format!(
            "{folder}: a file is damaged or missing, and nobody can be found in it. Nothing was changed. Put back your last copy of the \
             folder, or give a new one: the tickets that it does not know can enter a second time, so look at who shows them ({reason})"
        ),
        other => format!("{folder}: {other}"),
    }
}

fn what_to_do_at_the_door(folder: &str, error: &NotOpened) -> String {
    match error {
        NotOpened::Damaged { .. } | NotOpened::NoWayBack(_) => format!(
            "{folder}: a file is damaged or missing. Remove this folder, and start again: it only had the scans that got no answer. One of \
             them may be refused now: type `leave` and the ticket, then scan it again"
        ),
        other => format!("{folder}: {other}"),
    }
}

#[cfg(test)]
mod tests;
