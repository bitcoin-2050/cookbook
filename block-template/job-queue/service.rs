//! The queue as a program that other computers call: those who have a key, and nobody else.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bitcoin2050_private_line::{CallError, Caller, Door, KnownPeer, MOST_BYTES, Person};

use crate::journal::Journal;
use crate::queue::Queue;

/// Both ends give this name: a call to the queue is worth nothing in another program that has the same keys.
pub const PURPOSE: &str = "job queue v1";
/// How long somebody may stay on the line without asking anything.
const LONGEST_SILENCE: Duration = Duration::from_secs(60);
/// How many lines one key may have open. The house holds 256: a single key, stolen perhaps, must not take them all.
pub const MOST_LINES_OF_ONE: usize = 16;
/// How long somebody who is sent away has to hear why.
const TIME_TO_HEAR_NO: Duration = Duration::from_secs(1);
/// The words of the call: a question, and what comes back. A long answer, the list of a hundred thousand jobs, comes in pieces, and the last one says so.
const ASK: &str = "ask";
const A_PIECE: &str = "more";
const ANSWER: &str = "answer";
/// Between a person and the name of their worker, `ana/kitchen`. The name of a person is that of a file, and no file has this letter in its name: two
/// people are never taken for one another.
const PLACE: char = '/';
/// Between who asked and what, in the journal.
const WHO_THEN_WHAT: &str = " / ";

pub struct Service {
    queue: Queue,
    journal: Journal,
    /// Those who may send jobs, and take them out. The others take a job, and say what became of it.
    senders: Vec<String>,
}

/// What to say to who asked.
#[derive(Debug)]
pub enum Trouble {
    /// The question makes no sense, or cannot be done.
    Refused(String),
    /// The disk refuses: nothing that is said from now on would survive. The program must stop.
    Journal(io::Error),
}

impl From<String> for Trouble {
    fn from(words: String) -> Self {
        Self::Refused(words)
    }
}

impl Service {
    /// Starts again from the journal, at the moment 0 of the clock. What ran when the queue stopped still runs at the same place, with all its time.
    pub fn open(journal: &Path, senders: &[&str]) -> Result<Self, String> {
        let (journal, lines) = Journal::open(journal)?;
        let mut queue = Queue::new();
        for (number, line) in (2..).zip(lines) {
            let (who, what) = line.split_once(WHO_THEN_WHAT).unwrap_or_default();
            let outcome = match what.split_once(' ') {
                Some(("add", job)) => queue.add(job, who),
                Some(("runs", name)) => queue.was_given(name, who),
                Some(("again", name)) => queue.was_given_back(name),
                Some(("done", name)) => queue.was_done(name),
                Some(("cancel", name)) => queue.was_cancelled(name),
                _ => Err(format!("`{line}` is no line of a journal")),
            };
            outcome.map_err(|error| format!("line {number} of the journal: {error}"))?;
        }
        Ok(Self { queue, journal, senders: senders.iter().map(ToString::to_string).collect() })
    }

    /// `person` is the name of the key that was checked, and never what the caller says of itself. `now` is in seconds.
    pub fn answer(&mut self, person: &str, question: &str, now: u64) -> Result<String, Trouble> {
        let question = in_one_line(question)?;
        let (word, rest) = question.split_once(' ').unwrap_or((&question, ""));
        if matches!(word, "add" | "cancel") && !self.senders.iter().any(|sender| sender == person) {
            let words = format!("{person} takes jobs, and may not send or cancel any");
            return Err(Trouble::Refused(words));
        }
        // Somebody with several workers gives each a name: `next kitchen`, then `done export kitchen`.
        let (name, place) = rest.split_once(' ').unwrap_or((rest, ""));
        match word {
            "add" => {
                self.queue.add(rest, person)?;
                self.note(person, &question)?;
            }
            "next" => {
                let worker = worker_called(person, rest)?;
                let job = self.queue.next(&worker, now)?.ok_or("nothing is ready".to_owned())?;
                self.note(&worker, &format!("runs {job}"))?;
                return Ok(job);
            }
            "done" => {
                let worker = worker_called(person, place)?;
                self.queue.finish(name, &worker)?;
                self.note(&worker, &format!("done {name}"))?;
            }
            "again" => {
                let worker = worker_called(person, place)?;
                self.queue.give_back(name, &worker)?;
                self.note(&worker, &format!("again {name}"))?;
            }
            "cancel" => {
                self.queue.cancel(name)?;
                self.note(person, &format!("cancel {name}"))?;
            }
            "list" => return Ok(self.queue.list(now)?.join("\n")),
            _ => {
                let words = "ask add, next, done, again, cancel or list".to_owned();
                return Err(Trouble::Refused(words));
            }
        }
        Ok("noted".to_owned())
    }

    fn note(&mut self, who: &str, what: &str) -> Result<(), Trouble> {
        self.journal.write(&format!("{who}{WHO_THEN_WHAT}{what}")).map_err(Trouble::Journal)
    }
}

/// `ana`, or `ana/kitchen`.
fn worker_called(person: &str, place: &str) -> Result<String, String> {
    if place.contains(|letter: char| letter.is_whitespace() || letter.is_control()) {
        return Err(format!("{place}: the name of a worker is one word"));
    }
    Ok(if place.is_empty() { person.to_owned() } else { format!("{person}{PLACE}{place}") })
}

/// The words of a question, with one space between them. Many programs end what they send with the end of a line. A second line would be another
/// question, that the journal would take for one of its own: nobody writes two at once.
fn in_one_line(question: &str) -> Result<String, String> {
    if question.trim().contains(['\n', '\r']) {
        return Err("ask one thing at a time, on one line".to_owned());
    }
    Ok(question.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The queue behind its door.
pub struct House {
    door: Arc<Door>,
    service: Mutex<Service>,
    /// How many lines each person has open.
    lines: Mutex<HashMap<String, usize>>,
}

impl House {
    pub fn new(door: Arc<Door>, service: Service) -> Self {
        Self { door, service: Mutex::new(service), lines: Mutex::default() }
    }

    /// Answers somebody who was let in, until they hang up. `say` hears of those who are sent away. An error is one of the journal.
    pub fn converse(
        &self,
        mut peer: KnownPeer,
        clock: impl Fn() -> u64,
        say: impl Fn(&str),
    ) -> io::Result<()> {
        let person = peer.person().clone();
        let Some(_line) = OpenLine::of(&person.name, &self.lines) else {
            let words =
                format!("{} has {MOST_LINES_OF_ONE} lines open, and gets no more", person.name);
            say(&words);
            send_away(peer, &words);
            return Ok(());
        };
        peer.set_patience(LONGEST_SILENCE);
        // Whoever hangs up in the middle of an answer keeps the job for some time, and gets it again by asking again.
        while let Ok(question) = peer.hear(ASK) {
            // A line may stay open for days, and the key be taken out of the list meanwhile: it asks nothing more from then on.
            match self.door.still_lets_in(&person) {
                Ok(true) => {}
                Ok(false) => {
                    say(&format!("{} is no longer in the list: their line is closed", person.name));
                    send_away(peer, "this key is no longer in the list");
                    return Ok(());
                }
                Err(error) => {
                    say(&error.to_string()); // our own disk: they call again
                    return Ok(());
                }
            }
            let question = String::from_utf8_lossy(&question).into_owned();
            let mut service = held(&self.service);
            let answer = service.answer(&person.name, &question, clock());
            drop(service);
            let said = match answer {
                Ok(answer) => say_answer(&mut peer, answer.as_bytes()),
                Err(Trouble::Refused(words)) => peer.decline(&words),
                Err(Trouble::Journal(error)) => return Err(error),
            };
            if said.is_err() {
                break;
            }
        }
        Ok(())
    }
}

fn say_answer(peer: &mut KnownPeer, answer: &[u8]) -> Result<(), CallError> {
    let start_of_the_last = answer.len().saturating_sub(1) / MOST_BYTES * MOST_BYTES;
    let (before, last) = answer.split_at(start_of_the_last);
    for piece in before.chunks(MOST_BYTES) {
        peer.say(A_PIECE, piece)?;
    }
    peer.say(ANSWER, last)
}

/// Says why, and hangs up, whatever they do then.
fn send_away(mut peer: KnownPeer, why: &str) {
    peer.set_patience(TIME_TO_HEAR_NO);
    if peer.decline(why).is_ok() {
        peer.hang_up().ok(); // they may have left without a word
    }
}

/// One of the lines of somebody, until this goes.
struct OpenLine<'house> {
    name: &'house str,
    lines: &'house Mutex<HashMap<String, usize>>,
}

impl<'house> OpenLine<'house> {
    fn of(name: &'house str, lines: &'house Mutex<HashMap<String, usize>>) -> Option<Self> {
        let mut open = held(lines);
        let count = open.entry(name.to_owned()).or_default();
        if *count >= MOST_LINES_OF_ONE {
            return None;
        }
        *count += 1;
        Some(Self { name, lines })
    }
}

impl Drop for OpenLine<'_> {
    fn drop(&mut self) {
        if let Some(count) = held(self.lines).get_mut(self.name) {
            *count -= 1;
        }
    }
}

/// A thread that stopped left it right: each is changed in one step.
fn held<Thing>(thing: &Mutex<Thing>) -> MutexGuard<'_, Thing> {
    thing.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asks the queue one thing. A worker that keeps the line open does the same with `call`, then `ask_on` as often as it likes.
pub fn ask(
    address: &str,
    caller: &Caller,
    queue: &Person,
    question: &str,
) -> Result<String, CallError> {
    let mut line = caller.call(address, queue)?;
    let answer = ask_on(&mut line, question)?;
    line.hang_up()?;
    Ok(answer)
}

/// Asks one thing on a line that is open.
pub fn ask_on(line: &mut KnownPeer, question: &str) -> Result<String, CallError> {
    line.say(ASK, question.as_bytes())?;
    let mut answer = Vec::new();
    loop {
        let (word, piece) = line.hear_any()?;
        answer.extend(piece);
        match word.as_str() {
            A_PIECE => {}
            ANSWER => return Ok(String::from_utf8_lossy(&answer).into_owned()),
            _ => return Err(CallError::AnotherWord { heard: word, expected: ANSWER.to_owned() }),
        }
    }
}
