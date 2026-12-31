//! The line between the server and those who ask, over the internet: nobody else reads it, and nobody else is answered.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use bitcoin2050_private_line::{CallError, Caller, Door, KnownPeer, Person};

use crate::on_screen::on_screen;

use crate::messages::{Answer, Entry, Request};
use crate::values::Values;

/// Both ends give this name: these keys are worth nothing in another program.
pub const PURPOSE: &str = "message-server v2";
/// A site would rather go on without the answer.
pub const LONGEST_WAIT: Duration = Duration::from_secs(5);
/// On a line that was open. A server that lost its power, or a firewall that forgot the line, says nothing of it: after this time, we call again.
const LONGEST_WAIT_ON_AN_OLD_LINE: Duration = Duration::from_secs(2);
/// When we leave, how long we wait for the goodbye of a server that may be gone.
const TIME_FOR_A_GOODBYE: Duration = Duration::from_secs(1);
/// A line where nothing is asked for that long is closed. The next question opens another one.
const LONGEST_SILENCE: Duration = Duration::from_secs(10 * 60);

/// Make one when your program starts, and keep it: the line stays open from one question to the next.
pub struct Client {
    pub address: String,
    pub caller: Caller,
    pub server: Person,
    pub line: Option<KnownPeer>,
    /// All that one question may take, the call and a second try included.
    pub longest_wait: Duration,
}

/// The server learns that nothing more will come.
impl Drop for Client {
    fn drop(&mut self) {
        if let Some(mut line) = self.line.take() {
            line.set_patience(TIME_FOR_A_GOODBYE);
            line.hang_up().ok(); // it may be gone already
        }
    }
}

impl Client {
    /// Signs the keys of the day, unless they are there already: no question waits for that. It takes more than a second on a processor without
    /// instructions for SHA-256, and many times that when it has other things to do.
    pub fn new(address: &str, caller: Caller, server: Person) -> Self {
        caller.prepare().ok(); // if it cannot sign, the first question tries again and says why
        let address = address.to_owned();
        Self { address, caller, server, line: None, longest_wait: LONGEST_WAIT }
    }

    /// What this name holds, and `None` when nobody has given it a value. One that was removed is empty, and still has its change.
    pub fn get(&mut self, name: &str) -> Result<Option<Entry>, Box<dyn Error>> {
        match self.ask(&Request::Get { name: name.to_owned() })? {
            Answer::Value(entry) => Ok(Some(entry)),
            _ => Ok(None),
        }
    }

    /// Writes over the value that you have read: `seen` is its change, 0 when there was none. If somebody has written since, their value stays,
    /// and the error says it: it is for you to say whether yours still counts.
    pub fn set(&mut self, name: &str, value: &str, seen: u64) -> Result<Entry, Box<dyn Error>> {
        let mark = getrandom::u64()?; // the same for the second try that `ask` makes
        let (own_name, own_value) = (name.to_owned(), value.to_owned());
        match self.ask(&Request::Set { name: own_name, value: own_value, seen, mark }) {
            // By the mark, and not by the value: two servers that sell the last seat both write `full`.
            Ok(Answer::Value(entry)) if entry.mark == mark => Ok(entry),
            Ok(Answer::Value(entry)) if entry.value.is_empty() => {
                Err("somebody removed it meanwhile".into())
            }
            Ok(Answer::Value(entry)) => {
                let theirs = on_screen(entry.value);
                Err(format!("somebody wrote {theirs:?} meanwhile, and it stays").into())
            }
            Ok(_) => Err("this value is gone from the server".into()),
            Err(error) if error.downcast_ref().is_some_and(is_a_fall) => {
                Err(format!("{error}. It was written, or not: read it before you write again")
                    .into())
            }
            Err(error) => Err(error),
        }
    }

    /// An empty value takes the place of the old one, and is not forgotten: a call from before, that somebody held back, does not bring the old
    /// one back.
    pub fn remove(&mut self, name: &str, seen: u64) -> Result<Entry, Box<dyn Error>> {
        self.set(name, "", seen)
    }

    /// Gives the answer, or an error, in `longest_wait`.
    pub fn ask(&mut self, request: &Request) -> Result<Answer, Box<dyn Error>> {
        let message = request.to_bytes()?;
        let end = Instant::now() + self.longest_wait;
        let first = match self.line.take() {
            Some(line) => {
                self.ask_on(line, &message, end.min(Instant::now() + LONGEST_WAIT_ON_AN_OLD_LINE))
            }
            None => self.ask_on_a_new_line(&message, end),
        };
        let answer = match first {
            // The line fell, or the server started again. The same question twice changes nothing more: see `Values::set`.
            Err(error) if is_a_fall(&error) => self.ask_on_a_new_line(&message, end),
            first => first,
        };
        Answer::from_bytes(&answer?)
    }

    /// Every value, whatever they take together.
    pub fn all(&mut self) -> Result<Vec<Entry>, Box<dyn Error>> {
        let mut entries: Vec<Entry> = Vec::new();
        loop {
            let after = entries.last().map(|entry| entry.name.clone());
            match self.ask(&Request::List { after })? {
                Answer::List(more) if more.is_empty() => return Ok(entries),
                Answer::List(more) => entries.extend(more),
                _ => return Err("the server answers something else".into()),
            }
        }
    }

    fn ask_on_a_new_line(&mut self, message: &[u8], end: Instant) -> Result<Vec<u8>, CallError> {
        let time = end.saturating_duration_since(Instant::now());
        let line = self.caller.clone().within(time).call(&self.address, &self.server)?;
        self.ask_on(line, message, end)
    }

    /// Keeps the line for the next question when the answer has come.
    fn ask_on(
        &mut self,
        mut line: KnownPeer,
        message: &[u8],
        end: Instant,
    ) -> Result<Vec<u8>, CallError> {
        line.set_patience(end.saturating_duration_since(Instant::now()));
        line.say("ask", message)?;
        line.set_patience(end.saturating_duration_since(Instant::now()));
        let answer = line.hear("answer")?;
        self.line = Some(line);
        Ok(answer)
    }
}

/// Whether the answer may have been on its way.
fn is_a_fall(error: &CallError) -> bool {
    error.is_a_cut() || matches!(error, CallError::Silence | CallError::HungUp)
}

/// One line for the log, whatever a program puts in a name.
fn in_words(request: &Request) -> String {
    let words = match request {
        Request::Get { name } => format!("get {name}"),
        Request::Set { name, value, seen, .. } => {
            format!("set {name} to {value}, over change {seen}")
        }
        Request::List { after: None } => "all".to_owned(),
        Request::List { after: Some(name) } => format!("all after {name}"),
    };
    on_screen(words)
}

/// Answers one program until it hangs up. `log` is given what was asked.
pub fn answer_all(
    mut line: KnownPeer,
    list: &Door,
    values: &Mutex<Values>,
    log: impl Fn(&str),
) -> Result<(), CallError> {
    line.set_patience(LONGEST_SILENCE);
    loop {
        let message = line.hear("ask")?;
        // Somebody whose key was taken away an hour ago has a line that is still open.
        if !list.still_lets_in(line.person())? {
            return line.decline("this program is no longer in the list");
        }
        let answer = Request::from_bytes(&message).and_then(|request| {
            log(&format!("{}: {}", line.person().name, in_words(&request)));
            // Another thread that failed left whole values: they can still be read.
            values.lock().unwrap_or_else(PoisonError::into_inner).answer(request)?.to_bytes()
        });
        match answer {
            Ok(answer) => line.say("answer", &answer)?,
            Err(refusal) => line.decline(&refusal.to_string())?,
        }
    }
}
