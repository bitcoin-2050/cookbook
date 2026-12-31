//! Who is inside: each ticket lets one person in, whatever the number of doors, and a power cut forgets nobody.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::things::{KeptOpen, Key, Moment, NotDone, NotOpened, Thing, Things, key_of};

/// Drawn by the door for each ticket that it reads. When the line falls before the answer, the door asks again with the same number,
/// and has the same answer.
pub type Scan = [u8; 16];
/// What the folder keeps, as it is written there.
pub const KEPT: &str = "the people inside";

pub struct Hall {
    tickets: HashSet<String>,
    /// One entry for each person inside, and the last exit of each ticket. One door at a time from here on: two that read the same
    /// ticket cannot both be first.
    inside: Mutex<KeptOpen>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Welcome,
    Goodbye,
    AlreadyInside { for_seconds: u64, by: String },
    NotInside,
    NoSuchTicket,
}

impl Hall {
    /// `tickets` has those that you sold, one a line.
    pub fn open(folder: &Path, tickets: &str) -> Result<Self, NotOpened> {
        // Excel, and some editors under Windows, write this mark in front of a file, and nobody sees it.
        let tickets = tickets.trim_start_matches('\u{feff}');
        let tickets = tickets.lines().map(str::trim).filter(|ticket| !ticket.is_empty());
        let inside = Mutex::new(KeptOpen::new(Things::open_or_make(folder, KEPT)?));
        Ok(Self { tickets: tickets.map(str::to_owned).collect(), inside })
    }

    /// When it answers `Welcome`, the entry is on the disk for good.
    pub fn enter(&self, ticket: &str, door: &str, scan: Scan, now: u64) -> Result<Answer, NotDone> {
        if !self.tickets.contains(ticket) {
            return Ok(Answer::NoSuchTicket);
        }
        let key = key_of(ticket.as_bytes());
        let person = Entry { scan, door: door.to_owned(), ticket: ticket.to_owned() };
        // Nobody asks "is it used?" first: another door could pass between the question and the entry.
        self.inside().with(|inside| {
            match inside.change(&[], vec![(key, Thing { number: now, text: person.to_bytes() })]) {
                Ok(_) => Ok(Answer::Welcome),
                Err(NotDone::AlreadyThere(_)) => {
                    let there = inside.get(&key)?.unwrap_or_default();
                    let entry = Entry::from_bytes(&there.text);
                    let for_seconds = now.saturating_sub(there.number);
                    Ok(match entry {
                        Some(entry) if entry.scan == scan => Answer::Welcome, // the same person, asked twice
                        Some(entry) => Answer::AlreadyInside { for_seconds, by: entry.door },
                        None => Answer::AlreadyInside { for_seconds, by: String::new() },
                    })
                }
                Err(error) => Err(error),
            }
        })
    }

    /// Somebody goes out, and may come back. The number of the scan stays, in place of that of the exit before.
    pub fn leave(&self, ticket: &str, scan: Scan) -> Result<Answer, NotDone> {
        let (person, exit) = (key_of(ticket.as_bytes()), exit_of(ticket));
        self.inside().with(|inside| {
            let last_exit = inside.get(&exit)?;
            let taken = if last_exit.is_some() { vec![person, exit] } else { vec![person] };
            match inside.change(&taken, vec![(exit, Thing { number: 0, text: scan.to_vec() })]) {
                Ok(_) => Ok(Answer::Goodbye),
                Err(NotDone::NotThere(_)) => Ok(match last_exit {
                    Some(exit) if exit.text == scan => Answer::Goodbye, // the same exit, asked twice
                    _ => Answer::NotInside,
                }),
                Err(error) => Err(error),
            }
        })
    }

    /// The tickets inside, in order. The doors go on meanwhile.
    pub fn list(&self) -> Result<Vec<String>, NotDone> {
        let moment = self.inside().with(|inside| inside.now())?;
        tickets_in(&moment)
    }

    pub fn ticket_count(&self) -> usize {
        self.tickets.len()
    }

    fn inside(&self) -> MutexGuard<'_, KeptOpen> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The tickets inside at one moment, in order.
pub fn tickets_in(moment: &Moment) -> Result<Vec<String>, NotDone> {
    let mut tickets = Vec::new();
    // An exit has no name of a door: it is no entry.
    moment.each(|_, person| {
        tickets.extend(Entry::from_bytes(&person.text).map(|entry| entry.ticket));
    })?;
    tickets.sort();
    Ok(tickets)
}

/// Where the number of the last exit is kept. No ticket has a line in it: it is never the key of a person.
fn exit_of(ticket: &str) -> Key {
    key_of(format!("exit\n{ticket}").as_bytes())
}

/// What is kept of a person: the 16 bytes of the scan, the name of the door, and the ticket on the next line.
struct Entry {
    scan: Scan,
    door: String,
    ticket: String,
}

impl Entry {
    fn to_bytes(&self) -> Vec<u8> {
        [&self.scan, self.door.as_bytes(), b"\n", self.ticket.as_bytes()].concat()
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (scan, text) = bytes.split_first_chunk()?;
        let (door, ticket) = str::from_utf8(text).ok()?.split_once('\n')?;
        Some(Self { scan: *scan, door: door.to_owned(), ticket: ticket.to_owned() })
    }
}
