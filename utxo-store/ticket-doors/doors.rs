//! The line between the hall and its doors, over the Wi-Fi of the building: nobody else reads it, and nobody else opens a door.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bitcoin2050_private_line::{CallError, Caller, Door, KnownPeer, Person};

use crate::hall::{Answer, Hall, Scan};
use crate::things::{KeptOpen, Key, NotDone, Thing, Things, key_of};

/// Both ends give this name: these keys are worth nothing in another program.
pub const PURPOSE: &str = "ticket-doors v1";
/// What the folder of a door keeps, as it is written there.
pub const UNANSWERED: &str = "scans without an answer";
const PATIENCE_AT_THE_DOOR: Duration = Duration::from_secs(5);
/// Past that, the Wi-Fi is off, and a new call goes through sooner than this one.
const LONGEST_CALL: Duration = Duration::from_secs(15);
/// The hall lets a door go when it reads no ticket for that long: it calls again with the next one. A line that the Wi-Fi has cut takes a
/// place among the calls until then.
const LONGEST_SILENCE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Enter,
    Leave,
    /// Who is inside. It needs no ticket.
    List,
}

impl Order {
    fn word(self) -> &'static str {
        match self {
            Self::Enter => "enter",
            Self::Leave => "leave",
            Self::List => "list",
        }
    }
}

/// Why a scan has no answer: the door stays closed.
#[derive(Debug, PartialEq, Eq)]
pub enum NoAnswer {
    Call(CallError),
    OurDisk(String),
}

impl From<CallError> for NoAnswer {
    fn from(error: CallError) -> Self {
        Self::Call(error)
    }
}

impl Display for NoAnswer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Call(error) => write!(formatter, "{error}"),
            Self::OurDisk(error) => write!(formatter, "the disk of this door: {error}"),
        }
    }
}

/// What the hall says to a scanner that was taken out of its list while it had a line.
const OUT_OF_THE_LIST: &str = "this door is no longer in the list";

/// Whether the hall does not have this door in its list. To scan the ticket again here is worth nothing then: another door will do.
pub fn is_out_of_the_list(error: &NoAnswer) -> bool {
    match error {
        NoAnswer::Call(CallError::Refused) => true, // it called again, and was not let in
        NoAnswer::Call(CallError::Declined(reason)) => reason == OUT_OF_THE_LIST,
        _ => false,
    }
}

/// What the hall says: whether to open, and why.
#[derive(Debug, PartialEq, Eq)]
pub struct Verdict {
    pub opens: bool,
    pub text: String,
}

/// One door. It calls the hall with the first ticket, and keeps the line for the next ones.
pub struct Scanner {
    address: String,
    caller: Caller,
    hall: Person,
    line: Option<Line>,
    /// A call that is not through yet.
    calling: Option<Receiver<Result<Line, CallError>>>,
    /// The number of each scan that has no answer yet. It is on the disk of the door: this program may stop before the answer comes.
    unanswered: KeptOpen,
    /// How long a person waits at the door before the answer.
    pub patience: Duration,
}

struct Line {
    hall: KnownPeer,
    /// When the hall spoke to us last.
    last_word: Instant,
}

/// The hall learns that nothing more will come.
impl Drop for Scanner {
    fn drop(&mut self) {
        if let Some(line) = self.line.take() {
            line.hall.hang_up().ok(); // it may be gone already
        }
    }
}

impl Scanner {
    /// Signs the keys of the day, unless they are there already: the first person at the door does not wait for that, seconds on a small computer.
    pub fn new(address: &str, caller: Caller, hall: Person, unanswered: Things) -> Self {
        caller.prepare().ok(); // if it cannot sign, the first scan tries again and says why
        let address = address.to_owned();
        let (unanswered, patience) = (KeptOpen::new(unanswered), PATIENCE_AT_THE_DOOR);
        Self { address, caller, hall, line: None, calling: None, unanswered, patience }
    }

    /// An error is no answer: leave the door closed, and show the ticket again. It is then the same scan, and the hall says what it had
    /// said, even an hour later: nobody is refused for a line that fell.
    pub fn ask(&mut self, order: Order, ticket: &str) -> Result<Verdict, NoAnswer> {
        let end = Instant::now() + self.patience;
        let key = key_of(format!("{} {ticket}", order.word()).as_bytes());
        let scan = self.number_of(key)?;
        let verdict = match self.ask_once(order, &scan, ticket, end) {
            // The Wi-Fi fell, before the hall heard us or after: we call again, if there is time left.
            Err(
                CallError::Silence
                | CallError::HungUp
                | CallError::HungUpAtTheDoor
                | CallError::Cut,
            ) => self.ask_once(order, &scan, ticket, end)?,
            answer => answer?,
        };
        // Before the door opens: whoever shows this ticket next is somebody else.
        let forgotten = self.unanswered.with(|scans| scans.change(&[key], Vec::new()));
        forgotten.map_err(|error| on_our_disk(&error))?;
        Ok(verdict)
    }

    /// The number that this scan has already, or a new one.
    fn number_of(&mut self, key: Key) -> Result<Vec<u8>, NoAnswer> {
        let known = self.unanswered.with(|scans| scans.get(&key));
        if let Some(scan) = known.map_err(|error| on_our_disk(&error))? {
            return Ok(scan.text);
        }
        let mut scan: Scan = [0; 16];
        getrandom::fill(&mut scan).map_err(|_| CallError::NoRandomness)?;
        let scan = Thing { number: 0, text: scan.to_vec() };
        let written = self.unanswered.with(|scans| scans.change(&[], vec![(key, scan.clone())]));
        written.map_err(|error| on_our_disk(&error))?;
        Ok(scan.text)
    }

    fn ask_once(
        &mut self,
        order: Order,
        scan: &[u8],
        ticket: &str,
        end: Instant,
    ) -> Result<Verdict, CallError> {
        let mut line = self.line_before(end)?;
        let we_wait_until = milliseconds(end.saturating_duration_since(line.last_word));
        let request = [scan, &we_wait_until.to_be_bytes(), ticket.as_bytes()].concat();
        let left = end.saturating_duration_since(Instant::now());
        line.hall.set_patience(left);
        line.hall.say(order.word(), &request)?;
        let (word, text) = line.hall.hear_within(left)?.ok_or(CallError::Silence)?;
        self.line = Some(Line { last_word: Instant::now(), ..line });
        Ok(Verdict { opens: word == "yes", text: String::from_utf8_lossy(&text).into_owned() })
    }

    /// The line that we have, or a new call. With somebody who disturbs the Wi-Fi, or when a slow computer signs its keys of the next day, a call
    /// takes longer than a person waits: it goes on by itself then, and serves the next scan.
    fn line_before(&mut self, end: Instant) -> Result<Line, CallError> {
        if let Some(line) = self.line.take() {
            return Ok(line);
        }
        let calling = self.calling.take().unwrap_or_else(|| self.start_a_call());
        match calling.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => {
                self.calling = Some(calling);
                Err(CallError::Silence)
            }
            Err(RecvTimeoutError::Disconnected) => Err(CallError::HungUpAtTheDoor), // its thread has stopped
        }
    }

    fn start_a_call(&self) -> Receiver<Result<Line, CallError>> {
        let (done, calling) = sync_channel(1);
        let (address, caller) = (self.address.clone(), self.caller.clone());
        let hall = self.hall.clone();
        thread::spawn(move || {
            let hall = caller.within(LONGEST_CALL).call(&address, &hall);
            done.send(hall.map(|hall| Line { hall, last_word: Instant::now() })).ok()
        });
        calling
    }
}

fn on_our_disk(error: &NotDone) -> NoAnswer {
    NoAnswer::OurDisk(error.to_string())
}

fn milliseconds(time: Duration) -> u64 {
    time.as_millis().try_into().unwrap_or(u64::MAX)
}

/// The hall: answers one door until it hangs up. `log` is given each thing done.
pub fn answer_door(
    mut line: KnownPeer,
    list_of_doors: &Door,
    hall: &Hall,
    log: impl Fn(&str),
) -> Result<(), CallError> {
    line.set_patience(LONGEST_SILENCE);
    let door = line.person().name.clone();
    let mut our_last_word = Instant::now();
    while let Some((word, request)) = line.hear_within(LONGEST_SILENCE)? {
        // A scanner that was stolen an hour ago has a line that is still open.
        if !list_of_doors.still_lets_in(line.person())? {
            return line.decline(OUT_OF_THE_LIST);
        }
        let Some(request) = Request::from_bytes(&word, &request) else {
            return line.decline("this is not a request");
        };
        // Somebody on the Wi-Fi may hold a true scan back, and let it go when that person has come and gone by another door. The door has
        // stopped waiting for this answer. If it is still there, it calls again.
        if milliseconds(our_last_word.elapsed()) > request.door_waits_until {
            log(&format!("{door}: {word} came too late, and is not done"));
            line.set_patience(PATIENCE_AT_THE_DOOR);
            return line.hang_up();
        }
        let verdict = match verdict_on(&request, &door, hall) {
            Ok(verdict) => verdict,
            // The disk of the hall failed, and may have the entry or not. This is no answer: the door keeps the number of the scan.
            Err(error) => {
                log(&format!("{door}: {word} failed: {error}"));
                return line.decline(&error.to_string());
            }
        };
        log(&format!("{door}: {word} {}", verdict.text));
        line.say(if verdict.opens { "yes" } else { "no" }, verdict.text.as_bytes())?;
        our_last_word = Instant::now();
    }
    Ok(())
}

/// What a door asks: the 16 bytes of the scan, the 8 of its patience, and the ticket.
struct Request<'request> {
    order: Order,
    scan: Scan,
    /// In milliseconds after the last word of the hall: the two clocks have nothing to agree on.
    door_waits_until: u64,
    ticket: &'request str,
}

impl<'request> Request<'request> {
    fn from_bytes(word: &str, bytes: &'request [u8]) -> Option<Self> {
        let mut orders = [Order::Enter, Order::Leave, Order::List].into_iter();
        let order = orders.find(|order| order.word() == word)?;
        let (scan, bytes) = bytes.split_first_chunk()?;
        let (door_waits_until, ticket) = bytes.split_first_chunk()?;
        let door_waits_until = u64::from_be_bytes(*door_waits_until);
        Some(Self { order, scan: *scan, door_waits_until, ticket: str::from_utf8(ticket).ok()? })
    }
}

fn verdict_on(request: &Request, door: &str, hall: &Hall) -> Result<Verdict, NotDone> {
    let Request { order, scan, ticket, .. } = *request;
    let answer = match order {
        Order::Enter => hall.enter(ticket, door, scan, seconds_now())?,
        Order::Leave => hall.leave(ticket, scan)?,
        Order::List => return list_of(hall),
    };
    let opens = matches!(answer, Answer::Welcome | Answer::Goodbye);
    Ok(Verdict { opens, text: answer.to_string() })
}

fn list_of(hall: &Hall) -> Result<Verdict, NotDone> {
    let tickets = hall.list()?;
    Ok(Verdict { opens: true, text: format!("{} inside: {}", tickets.len(), tickets.join(" ")) })
}

fn seconds_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

impl Display for Answer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Welcome => formatter.write_str("welcome"),
            Self::Goodbye => formatter.write_str("goodbye"),
            Self::AlreadyInside { for_seconds, by } => {
                write!(formatter, "already inside for {for_seconds} seconds, by the door {by}")
            }
            Self::NotInside => formatter.write_str("not inside"),
            Self::NoSuchTicket => formatter.write_str("no such ticket"),
        }
    }
}
