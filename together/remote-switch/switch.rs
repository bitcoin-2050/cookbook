//! A switch that people command from afar, and the order that each gives.

#![allow(dead_code, reason = "most programs take one side")]

use std::fmt::{self, Display};
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use bitcoin2050_private_line::{CallError, Caller, KeyFileError, KnownPeer, OwnKey, Person};

use crate::on_screen::on_screen;
use crate::whole_file::{with_ending, write_whole};

/// Both ends give this name: a key that opens another program does not open this one.
pub const PURPOSE: &str = "remote-switch v2";

/// What an order is worth, by the clock of the switch, from the moment when it has let somebody in: their program gives it at once. Somebody on
/// the line may keep it, to let it go when nobody looks. By then, the switch has hung up.
pub const TIME_TO_ORDER: Duration = Duration::from_secs(5);
/// What your command may take: a garage door is slow. Then it is stopped, for the others who wait for it.
const TIME_TO_TURN: Duration = Duration::from_secs(30);
const TIME_BETWEEN_LOOKS: Duration = Duration::from_millis(10);
/// What a person said stays short in our journal.
const LONGEST_ORDER_LETTERS: usize = 20;
/// How long a person waits until the switch has let them in, from the moment when they typed the order. Their program does not give an order that
/// they have forgotten.
const TIME_TO_COME_IN: Duration = Duration::from_secs(10);
/// How long a person waits for the answer: the time of the command, and that of the line.
const PATIENCE: Duration = Duration::from_secs(40);

/// `on` twice is `on`. An order such as "the other way round" would be a mistake: when the answer is lost, nobody knows whether to give it
/// again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    On,
    Off,
    State,
}

impl Order {
    pub fn called(name: &str) -> Result<Self, String> {
        match name {
            "on" => Ok(Self::On),
            "off" => Ok(Self::Off),
            "state" => Ok(Self::State),
            other => Err(format!("{other}: an order is on, off or state")),
        }
    }
}

impl Display for Order {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::On => "on",
            Self::Off => "off",
            Self::State => "state",
        })
    }
}

/// Why an order was not obeyed, or may not have been.
#[derive(Debug, PartialEq, Eq)]
pub enum NotDone {
    /// The switch did not let us in, or said no.
    Call(CallError),
    /// The signature of the day took all the time that an order has. It is made now.
    SignedTooLate,
    /// Another order was typed on this computer, while the call began.
    AnotherSince,
    /// The order was given, and the line fell before the answer.
    NobodyKnows(CallError),
}

impl From<CallError> for NotDone {
    fn from(error: CallError) -> Self {
        Self::Call(error)
    }
}

impl From<KeyFileError> for NotDone {
    fn from(error: KeyFileError) -> Self {
        Self::Call(error.into())
    }
}

impl Display for NotDone {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Call(error) => write!(formatter, "{error}"),
            Self::SignedTooLate => formatter.write_str(
                "this computer signed its keys of the day, and that took too long: the order is not given, type it again",
            ),
            Self::AnotherSince => {
                formatter.write_str("another order was typed here meanwhile: this one is not given")
            }
            Self::NobodyKnows(lost) => {
                write!(formatter, "{lost}. Was it done? Ask for the state")
            }
        }
    }
}

impl std::error::Error for NotDone {}

/// Gives an order, and says the state of the switch after it. `own_key` is the file of the secret key.
pub fn ask(
    address: &str,
    own_key: &Path,
    switch: &Person,
    order: Order,
) -> Result<String, NotDone> {
    ask_within(TIME_TO_COME_IN, address, own_key, switch, order)
}

/// The same, for a person who has their own idea of how long to wait at the door.
pub fn ask_within(
    time_to_come_in: Duration,
    address: &str,
    own_key: &Path,
    switch: &Person,
    order: Order,
) -> Result<String, NotDone> {
    let end = Instant::now() + time_to_come_in;
    let ours = Caller::new(PURPOSE, OwnKey::from_file(own_key)?);
    // To look changes nothing, and takes the place of no order.
    let typed = (order != Order::State).then(|| Typed::now(own_key));
    // Once a day, this signs, and is not cut short: a signature half made is lost with this program, and the next order would wait as long.
    ours.prepare().ok(); // if it cannot sign, the call tries again and says why
    let left = end.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(NotDone::SignedTooLate);
    }
    let mut switch = ours.within(left).call(address, switch)?;
    // Somebody on the line may have held back our first words, while another order was typed and obeyed.
    if typed.is_some_and(|typed| !typed.is_the_last()) {
        switch.hang_up().ok(); // nothing was asked: whether they hear it changes nothing
        return Err(NotDone::AnotherSince);
    }
    switch.set_patience(PATIENCE);
    let answer = switch
        .say("order", order.to_string().as_bytes())
        .and_then(|()| switch.hear("state"))
        .map_err(|error| match error {
            CallError::Declined(_) => NotDone::Call(error),
            // The line was cut, or somebody holds it.
            lost => NotDone::NobodyKnows(lost),
        })?;
    switch.hang_up().ok(); // we have the answer: whether they hear our goodbye changes nothing
    Ok(on_screen(&answer))
}

/// An order that was typed on this computer. Two of them may be on their way at once, and the last one is what the person wants. A file beside
/// the key knows which one it is.
struct Typed {
    file: PathBuf,
    /// Its own mark in the file. `None` where nobody can write, on a protected USB key for example: then an order is given all the same.
    mark: Option<String>,
}

impl Typed {
    fn now(own_key: &Path) -> Self {
        let file = with_ending(own_key, ".last-order");
        let mark = format!("{} {:?}", std::process::id(), SystemTime::now());
        let written = write_whole(&file, mark.as_bytes());
        Self { file, mark: written.ok().map(|()| mark) }
    }

    fn is_the_last(&self) -> bool {
        let last = fs::read_to_string(&self.file).ok();
        self.mark.is_none() || last == self.mark
    }
}

/// What is switched. Put your own here.
pub enum Target {
    /// A file that holds `on` or `off`, for another program to read.
    File(PathBuf),
    /// A command of yours, the program first. Its last word is `on`, `off` or `state`. It ends with 0 once this is done; for `state`, with 0 when it
    /// is on, and 1 when it is off, as `grep -q` does.
    Command(Vec<String>),
}

/// `off`, and the end of a line.
const LONGEST_STATE_BYTES: u64 = 4;

impl Target {
    /// Before the first order, that would be written over a file of yours, given by mistake. A state that the disk has damaged has its few letters, and
    /// the next order writes it again: it keeps nobody from the switch.
    pub fn check(&self) -> Result<(), String> {
        let Self::File(file) = self else { return Ok(()) };
        let is_ours =
            |metadata: &Metadata| metadata.is_file() && metadata.len() <= LONGEST_STATE_BYTES;
        let refused = |reason: &dyn Display| Err(format!("{}: {reason}", file.display()));
        match fs::metadata(file) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => refused(&error),
            Ok(metadata) if is_ours(&metadata) => Ok(()),
            Ok(_) => refused(
                &"this is not the file of a switch, that holds on or off: give another name",
            ),
        }
    }
}

pub struct Switch {
    target: Target,
    /// How many people were let in since the start.
    calls: AtomicU64,
    /// The call that gave the last order. One order after the other.
    last_call: Mutex<u64>,
}

impl Switch {
    pub fn new(target: Target) -> Self {
        Self { target, calls: AtomicU64::new(0), last_call: Mutex::new(0) }
    }

    /// Takes the order of somebody who was let in. `tell` has a line for all that is done and all that is refused, with their name, whether
    /// or not they hear the answer.
    pub fn obey(&self, mut person: KnownPeer, tell: impl Fn(String)) {
        // Their order can only be younger than this: their program gives it once it has heard that it is let in.
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let name = person.person().name.clone();
        person.set_patience(TIME_TO_ORDER);
        let order: String = match person.hear("order") {
            Ok(order) => on_screen(&order).chars().take(LONGEST_ORDER_LETTERS).collect(),
            Err(error) => {
                person.decline("no order came in time").ok(); // they may be gone
                tell(format!("{name}: no order: {error}"));
                return;
            }
        };
        let done = Order::called(&order).and_then(|order| self.turn(order, call));
        let answered = match &done {
            Ok(state) => {
                tell(format!("{name}: {order}"));
                person.say("state", state.to_string().as_bytes())
            }
            Err(reason) => {
                tell(format!("{name}: refused: {reason}"));
                person.decline(reason)
            }
        };
        if let Err(error) = answered.and_then(|()| person.hang_up()) {
            tell(format!("{name}: they may not know it: {error}"));
        }
    }

    /// Does what is asked, and gives the state after it. Of the orders of two people, the one of the last who was let in is the one that counts, even
    /// when the other comes after it. Of two orders that one person types, `ask` gives the last one alone.
    fn turn(&self, order: Order, call: u64) -> Result<Order, String> {
        let mut last_call = self.last_call.lock().unwrap_or_else(PoisonError::into_inner);
        if order != Order::State {
            if call < *last_call {
                return Err("a newer order was obeyed meanwhile".to_owned());
            }
            *last_call = call;
        }
        match &self.target {
            Target::File(file) => turn_in_file(file, order),
            Target::Command(words) => run_command(words, order),
        }
    }
}

fn turn_in_file(file: &Path, order: Order) -> Result<Order, String> {
    if order != Order::State {
        write_whole(file, order.to_string().as_bytes())?;
        return Ok(order);
    }
    let in_file = |error: &dyn Display| format!("{}: {error}", file.display());
    let state = match fs::read_to_string(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Order::Off),
        state => state.map_err(|error| in_file(&error))?,
    };
    match state.trim() {
        "on" => Ok(Order::On),
        "off" => Ok(Order::Off),
        _ => Err(in_file(&"this is neither on nor off")),
    }
}

fn run_command(words: &[String], order: Order) -> Result<Order, String> {
    let (program, words) = words.split_first().ok_or("there is no command")?;
    let in_command = |error: &dyn Display| format!("{program} {order}: {error}");
    let mut command = Command::new(program);
    let command = command.args(words).arg(order.to_string()).stdin(Stdio::null());
    let mut running = command.spawn().map_err(|error| in_command(&error))?;
    let end = Instant::now() + TIME_TO_TURN;
    let ended = loop {
        match running.try_wait().map_err(|error| in_command(&error))? {
            Some(ended) => break ended,
            None if Instant::now() < end => thread::sleep(TIME_BETWEEN_LOOKS),
            None => {
                running.kill().and_then(|()| running.wait()).ok(); // it may have ended meanwhile
                return Err(in_command(&"it took too long, and was stopped"));
            }
        }
    };
    match (order, ended.code()) {
        (Order::State, Some(0)) => Ok(Order::On),
        (Order::State, Some(1)) => Ok(Order::Off),
        (Order::On | Order::Off, Some(0)) => Ok(order),
        _ => Err(in_command(&ended)),
    }
}
