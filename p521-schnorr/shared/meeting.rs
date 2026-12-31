//! Several people at once, each at their own computer: everybody calls everybody, over calls that nobody else reads, and each knows who is at
//! the other end.
//!
//! They all hold the same folder: `ana.public`, `ben.public`, and a file `addresses` with a line for each, `ana 203.0.113.7:7521`. The last
//! one in the order of the names calls the others, and needs no address.
//!
//! A line that is cut stops nobody: they call again, and go on from the last word that each has heard. Somebody whose program stopped comes
//! back too: all start again from the beginning, with what each has on their disk.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::error::Error;
use std::fmt::{self, Display};
use std::fs;
use std::mem::{replace, take};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_p521_schnorr::{PublicKey, SecretKey, wipe};

use crate::known_peer::{
    CallError, Door, KnownPeer, People, Person, call, read_person, read_secret_key, serve,
};

const TIME_BETWEEN_CALLS: Duration = Duration::from_millis(300);
/// How long to listen to one of them before looking whether somebody else calls.
const TURN: Duration = Duration::from_millis(50);
/// And how long to listen when there is something else to do.
const SHORT_TURN: Duration = Duration::from_millis(1);
/// How long whoever is back has to say where we were.
const TIME_TO_GO_ON: Duration = Duration::from_secs(10);
/// How long the others have to hear that we stop.
const TIME_TO_HEAR_US: Duration = Duration::from_secs(2);
/// The first word on a new line: who I am in this meeting, and how many words I have heard.
const WHERE: &str = "where";
/// And the last one of all.
const LEAVING: &str = "leaving";
/// Nobody is more than one step ahead of me. What somebody says beyond waits in the line, and does not fill the memory.
const MOST_WORDS_AHEAD: usize = 4;
/// What the others say of whoever is missing, after their names.
const DID_NOT_COME: &str = " did not come";
const PUBLIC: &str = "public";
const ADDRESSES: &str = "addresses";

/// The people of the folder, in the order of the alphabet, capitals or not: it is the same for all of them.
pub struct Members {
    folder: PathBuf,
    pub people: Vec<Person>,
    addresses: HashMap<String, String>,
}

impl Members {
    pub fn read(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let in_file =
            |path: &Path, error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let mut people = Vec::new();
        for entry in fs::read_dir(folder).map_err(|error| in_file(folder, &error))? {
            let path = entry.map_err(|error| in_file(folder, &error))?.path();
            if path.extension().is_some_and(|ending| ending == PUBLIC) {
                people.push(read_person(&path)?);
            }
        }
        // `Ben` comes after `ana`, as anybody expects. The name as it is decides between `Ana` and `ana`.
        people.sort_by_cached_key(|person| (person.name.to_lowercase(), person.name.clone()));

        let path = folder.join(ADDRESSES);
        let text = fs::read_to_string(&path).map_err(|error| in_file(&path, &error))?;
        let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let addresses = lines.map(|line| {
            // A name may have a space in it, and an address has none.
            let (name, address) = line.rsplit_once(char::is_whitespace)?;
            Some((name.trim_end().to_owned(), address.to_owned()))
        });
        let addresses: Option<HashMap<String, String>> = addresses.collect();
        let addresses =
            addresses.ok_or_else(|| in_file(&path, &"a line is a name, then an address"))?;
        Ok(Self { folder: folder.to_owned(), people, addresses })
    }

    /// Whose key this is.
    pub fn name_of(&self, key: &PublicKey) -> Result<&str, String> {
        let person = self.people.iter().find(|person| person.key == *key);
        person.map(|person| person.name.as_str()).ok_or_else(|| {
            format!("{}: your public key is not in this folder", self.folder.display())
        })
    }

    pub fn names(&self) -> Vec<&str> {
        self.people.iter().map(|person| person.name.as_str()).collect()
    }

    /// The place of a person in the order of the names, from 1.
    pub fn number_of(&self, name: &str) -> Result<u16, String> {
        let number = u16::try_from(self.place_of(name)? + 1);
        number.map_err(|_| format!("{}: too many people", self.folder.display()))
    }

    fn person(&self, name: &str) -> Result<&Person, String> {
        Ok(&self.people[self.place_of(name)?])
    }

    fn is_before(&self, name: &str, other: &str) -> bool {
        self.place_of(name).ok() < self.place_of(other).ok()
    }

    fn place_of(&self, name: &str) -> Result<usize, String> {
        let place = self.people.iter().position(|person| person.name == name);
        place.ok_or_else(|| format!("{}: no {name}.{PUBLIC} there", self.folder.display()))
    }

    fn address_of(&self, name: &str) -> Result<&str, String> {
        let missing =
            || format!("{}: no address for {name}", self.folder.join(ADDRESSES).display());
        self.addresses.get(name).map(String::as_str).ok_or_else(missing)
    }
}

#[derive(Clone, Copy)]
pub struct Patience {
    /// How long to wait until everybody is there, or is back.
    pub to_come: Duration,
    /// How long to wait for one word once they are. After that, the line is taken for cut.
    pub to_answer: Duration,
}

impl Patience {
    pub const USUAL: Self =
        Self { to_come: Duration::from_secs(600), to_answer: Duration::from_secs(60) };
}

/// A call with each of the others.
pub struct Meeting<'meeting> {
    me: String,
    /// In the order of the names, without me. I call those who come before me, and the others call me.
    others: Vec<Other<'meeting>>,
    /// Drawn when the program starts, or starts again.
    run: RunNumber,
    members: &'meeting Members,
    purpose: &'meeting str,
    secret_key: &'meeting Path,
    patience: Patience,
    told: &'meeting dyn Fn(&str),
    sender: Sender<Arrival>,
    arrivals: Receiver<Arrival>,
    /// Why those who are nobody of ours did not come in.
    strangers: BTreeSet<String>,
    /// The place of the first of them who stopped, when, and their words.
    stopped: Option<(usize, Instant, String)>,
}

type RunNumber = [u8; 16];

/// One of the others, and what we said to each other.
struct Other<'meeting> {
    name: &'meeting str,
    line: Line,
    /// A thread calls them now.
    is_being_called: bool,
    last_called: Option<Instant>,
    /// Once they were here.
    run: Option<RunNumber>,
    /// Every word that I said, to say it again if the line was cut before they heard it.
    said: Vec<Said>,
    heard_count: usize,
    /// What they said, and that we have not needed yet.
    heard: VecDeque<Said>,
    /// They said their last word.
    has_left: bool,
}

enum Line {
    /// They are not there, and we wait for them until then.
    Away(Instant),
    /// A new line. They have not said yet what they heard on the one before, and we wait for it until then.
    New(KnownPeer, Instant),
    Open(KnownPeer),
}

struct Said {
    word: String,
    bytes: Vec<u8>,
}

/// Some of it is secret.
impl Drop for Said {
    fn drop(&mut self) {
        wipe(&mut self.bytes);
    }
}

impl<'meeting> Meeting<'meeting> {
    /// Waits until everybody of `with` is there. `purpose` is the name and the version of your program. `told` hears what happens meanwhile:
    /// who is waited for, and the strangers who call.
    pub fn gather(
        purpose: &'meeting str,
        secret_key: &'meeting Path,
        members: &'meeting Members,
        with: &[&'meeting str],
        patience: Patience,
        told: &'meeting dyn Fn(&str),
    ) -> Result<Self, Box<dyn Error>> {
        let me = members.name_of(read_secret_key(secret_key)?.public_key())?.to_owned();
        for name in with {
            members.place_of(name)?;
        }
        let is_one_of_them = |name: &&str| *name != me && with.contains(name);
        let with: Vec<&str> = members.names().into_iter().filter(is_one_of_them).collect();
        let (sender, arrivals) = channel();
        if with.last().is_some_and(|last| members.is_before(&me, last)) {
            let people = People::in_folder(&members.folder)?;
            let door = Door::new(purpose, read_secret_key(secret_key)?, people);
            answer_calls(members.address_of(&me)?, door, sender.clone())?;
        }
        let end = Instant::now() + patience.to_come;
        let others = with.into_iter().map(|name| Other::not_there_yet(name, end)).collect();
        let run = fresh_run_number()?;
        let mut meeting = Self {
            me,
            others,
            run,
            members,
            purpose,
            secret_key,
            patience,
            told,
            sender,
            arrivals,
            strangers: BTreeSet::new(),
            stopped: None,
        };
        match meeting.come_together() {
            Ok(()) => Ok(meeting),
            Err(error) => {
                meeting.say_that_we_stop(error.as_ref());
                Err(meeting.in_words_for_me(error))
            }
        }
    }

    pub fn me(&self) -> &str {
        &self.me
    }

    pub fn tell(&self, line: &str) {
        (self.told)(line);
    }

    /// Does this work with all of them, and leaves once they have heard our last word. If one of them comes back after their program stopped, all begin
    /// the work again: it must know by itself what is done already.
    pub fn until_done<Done>(
        mut self,
        mut work: impl FnMut(&mut Self) -> Result<Done, Box<dyn Error>>,
    ) -> Result<Done, Box<dyn Error>> {
        let mut done = work(&mut self);
        while let Some(error) = done.as_ref().err().filter(|error| error.is::<StartedAgain>()) {
            self.tell(&format!("{error}. So do we"));
            self.forget_what_was_said()?;
            done = self.come_together().and_then(|()| work(&mut self));
        }
        match &done {
            Ok(_) => self.say_goodbye(),
            Err(error) => self.say_that_we_stop(error.as_ref()),
        }
        done.map_err(|error| self.in_words_for_me(error))
    }

    /// Those who no longer wait for me tell everybody that I did not come. I am here, and my line is slow, or my program started late.
    fn in_words_for_me(&self, error: Box<dyn Error>) -> Box<dyn Error> {
        let missing =
            error.downcast_ref().and_then(|Stopped(words)| words.strip_suffix(DID_NOT_COME));
        if missing.is_none_or(|names| names.split(" and ").all(|name| name != self.me)) {
            return error;
        }
        "you came too late, or your line is too slow: the others no longer wait".into()
    }

    /// Everybody says something to each of the others, at the same step. `say_to` gives what I say to one of them, or to myself. What comes back
    /// is what I heard from each, in the order of the names, mine at its place.
    pub fn exchange(
        &mut self,
        step: &str,
        say_to: impl Fn(&str) -> Result<Vec<u8>, Box<dyn Error>>,
    ) -> Result<Vec<Heard>, Box<dyn Error>> {
        self.exchange_with(self.patience, step, say_to)
    }

    fn exchange_with(
        &mut self,
        patience: Patience,
        step: &str,
        say_to: impl Fn(&str) -> Result<Vec<u8>, Box<dyn Error>>,
    ) -> Result<Vec<Heard>, Box<dyn Error>> {
        for place in 0..self.others.len() {
            let bytes = say_to(self.others[place].name)?;
            self.others[place].said.push(Said { word: step.to_owned(), bytes });
            self.say_from(place, self.others[place].said.len() - 1)?;
        }
        let mut heard = vec![Heard { name: self.me.clone(), bytes: say_to(&self.me)? }];
        for place in 0..self.others.len() {
            let bytes = self.hear(place, step, patience)?;
            heard.push(Heard { name: self.others[place].name.to_owned(), bytes });
        }
        heard.sort_by_key(|one| self.members.place_of(&one.name).ok());
        Ok(heard)
    }

    /// Goes on only if everybody has the same bytes: the text to sign, for example.
    pub fn agree_on(&mut self, step: &str, own: &[u8]) -> Result<(), Box<dyn Error>> {
        let heard = self.exchange(step, |_| Ok(own.to_vec()))?;
        match heard.iter().find(|other| other.bytes != own) {
            Some(other) => {
                let theirs = crate::known_peer::readable(&other.bytes);
                Err(format!("{} has another {step}: {theirs}", other.name).into())
            }
            None => Ok(()),
        }
    }

    /// As a program that has just started.
    fn forget_what_was_said(&mut self) -> Result<(), Box<dyn Error>> {
        self.run = fresh_run_number()?;
        let end = Instant::now() + self.patience.to_come;
        for other in &mut self.others {
            let is_being_called = other.is_being_called;
            *other = Other { is_being_called, ..Other::not_there_yet(other.name, end) };
        }
        Ok(())
    }

    /// Until everybody has a line with everybody.
    fn come_together(&mut self) -> Result<(), Box<dyn Error>> {
        loop {
            // Nothing begins before all have seen all the others, and they may still wait for somebody.
            let patience = Patience { to_answer: self.patience.to_come, ..self.patience };
            let here = self.wait_for_all();
            let here = here.and_then(|()| self.exchange_with(patience, "here", |_| Ok(Vec::new())));
            match here {
                Err(error) if error.is::<StartedAgain>() => self.forget_what_was_said()?,
                here => return here.map(|_| ()),
            }
        }
    }

    fn wait_for_all(&mut self) -> Result<(), Box<dyn Error>> {
        let end = Instant::now() + self.patience.to_come;
        let mut last_missing = String::new();
        loop {
            let missing = self.others.iter().filter(|other| !matches!(other.line, Line::Open(_)));
            let missing = missing.map(|other| other.name).collect::<Vec<_>>().join(" and ");
            if missing.is_empty() {
                return Ok(());
            }
            if Instant::now() >= end {
                return Err(Stopped(format!("{missing}{DID_NOT_COME}")).into());
            }
            if missing != last_missing {
                self.tell(&format!("waiting for {missing}"));
                last_missing.clone_from(&missing);
            }
            self.look_around(None)?;
        }
    }

    /// Says to this one all that I said from this place on. If the line is cut, they hear it when they are back.
    fn say_from(&mut self, place: usize, first: usize) -> Result<(), Box<dyn Error>> {
        let other = &mut self.others[place];
        let Line::Open(line) = &mut other.line else { return Ok(()) };
        for Said { word, bytes } in &other.said[first..] {
            match line.say(word, bytes) {
                Err(error) if is_worth_another_call(&error) => {
                    self.lose(place, &error);
                    break;
                }
                said => said.map_err(|error| format!("{}: {error}", other.name))?,
            }
        }
        Ok(())
    }

    fn hear(
        &mut self,
        place: usize,
        step: &str,
        patience: Patience,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let end = Instant::now() + patience.to_answer + patience.to_come;
        let mut silent_since = Instant::now();
        loop {
            let other = &mut self.others[place];
            let name = other.name;
            if let Some(mut said) = other.heard.pop_front() {
                let words = format!("{name}: they said {:?} instead of {step:?}", said.word);
                return if said.word == step {
                    Ok(take(&mut said.bytes))
                } else {
                    Err(words.into())
                };
            }
            if let Some((_, _, words)) = self.stopped.as_ref().filter(|(who, ..)| *who == place) {
                return Err(Stopped(words.clone()).into());
            }
            match other.line {
                Line::Open(_) if Instant::now() >= end => {
                    return Err(ended(name, CallError::Silence));
                }
                Line::Open(_) if silent_since.elapsed() >= patience.to_answer => {
                    self.lose(place, &CallError::Silence);
                }
                Line::Open(_) => {}
                Line::Away(until) if Instant::now() >= until.min(end) => {
                    return Err(Stopped(format!("{name} did not come back")).into());
                }
                Line::Away(_) | Line::New(..) => silent_since = Instant::now(),
            }
            self.look_around(Some(place))?;
        }
    }

    /// The line is cut. Whoever called calls again.
    fn lose(&mut self, place: usize, why: &CallError) {
        let other = &mut self.others[place];
        other.line = Line::Away(Instant::now() + self.patience.to_come);
        if other.has_left {
            return; // they have all that they came for, and so have we
        }
        let why = if why.is_a_cut() { "the line is cut".to_owned() } else { why.to_string() };
        self.tell(&format!("{}: {why}. Waiting for them to be back", self.others[place].name));
    }

    /// One turn, that lasts longer when nothing happens: calls those who are away and whom I call, opens the lines that are new, and listens to everybody,
    /// since one who hangs up may need us. `awaited` is the one whose words we need now.
    fn look_around(&mut self, awaited: Option<usize>) -> Result<(), Box<dyn Error>> {
        for place in 0..self.others.len() {
            self.call_if_away(place)?;
        }
        let awaited = awaited.filter(|place| matches!(self.others[*place].line, Line::Open(_)));
        let time = if awaited.is_some() { Duration::ZERO } else { TURN };
        if let Ok(arrival) = self.arrivals.recv_timeout(time) {
            self.take_the_line(arrival)?;
        }
        for place in 0..self.others.len() {
            self.open_if_new(place)?;
            self.listen(place, if awaited == Some(place) { TURN } else { SHORT_TURN })?;
        }
        match &self.stopped {
            // What the others said at the same step may still be on its way.
            Some((_, since, words)) if since.elapsed() >= TIME_TO_HEAR_US => {
                Err(Stopped(words.clone()).into())
            }
            _ => Ok(()),
        }
    }

    fn listen(&mut self, place: usize, time: Duration) -> Result<(), Box<dyn Error>> {
        let other = &mut self.others[place];
        let Line::Open(line) = &mut other.line else { return Ok(()) };
        let has_stopped = self.stopped.as_ref().is_some_and(|(who, ..)| *who == place);
        if has_stopped || other.heard.len() >= MOST_WORDS_AHEAD {
            return Ok(());
        }
        match line.hear_within(time) {
            Ok(Some((word, bytes))) => {
                other.has_left = word == LEAVING;
                other.heard.push_back(Said { word, bytes });
                other.heard_count += 1;
                // They say this one after they heard all of mine but the last: these are not needed any more.
                let heard_by_them = other.said.len().min(other.heard_count - 1);
                other.said[..heard_by_them].iter_mut().for_each(|said| wipe(&mut said.bytes));
            }
            Ok(None) => {}
            Err(error) if is_worth_another_call(&error) => self.lose(place, &error),
            Err(CallError::Declined(words)) => {
                self.stopped.get_or_insert((place, Instant::now(), words));
            }
            Err(error) => return Err(ended(other.name, error)),
        }
        Ok(())
    }

    fn call_if_away(&mut self, place: usize) -> Result<(), Box<dyn Error>> {
        let other = &mut self.others[place];
        let Line::Away(end) = other.line else { return Ok(()) };
        let is_soon = other.last_called.is_some_and(|last| last.elapsed() < TIME_BETWEEN_CALLS);
        let is_for_them_to_call = self.members.is_before(&self.me, other.name);
        if is_for_them_to_call || other.is_being_called || is_soon || Instant::now() >= end {
            return Ok(());
        }
        let own_key = read_secret_key(self.secret_key)?;
        let person = self.members.person(other.name)?.clone();
        let address = self.members.address_of(other.name)?.to_owned();
        let (purpose, sender) = (self.purpose.to_owned(), self.sender.clone());
        (other.is_being_called, other.last_called) = (true, Some(Instant::now()));
        thread::spawn(move || {
            let answered = call_until_they_are_there(&address, &purpose, &own_key, &person, end);
            sender.send(Arrival::Answered(person.name, answered)).ok(); // the meeting may be over
        });
        Ok(())
    }

    fn take_the_line(&mut self, arrival: Arrival) -> Result<(), Box<dyn Error>> {
        if let Arrival::Answered(name, _) = &arrival {
            for called in self.others.iter_mut().filter(|other| other.name == name) {
                called.is_being_called = false;
            }
        }
        let mut line = match arrival {
            Arrival::Called(Ok(line)) | Arrival::Answered(_, Ok(line)) => line,
            Arrival::Called(Err(error)) => {
                let says_nothing = error.is_a_cut() || error == CallError::Silence;
                let why =
                    if says_nothing { "they say nothing".to_owned() } else { error.to_string() };
                // Whoever calls a thousand times is told once.
                if !self.strangers.contains(&why) {
                    self.tell(&format!("a stranger calls. {why}"));
                    self.strangers.insert(why);
                }
                return Ok(());
            }
            // We called until the end: they did not come, and this is the last reason.
            Arrival::Answered(name, Err(error)) if is_worth_another_call(&error) => {
                self.tell(&format!("{name}: {error}"));
                return Ok(());
            }
            Arrival::Answered(name, Err(error)) => return Err(format!("{name}: {error}").into()),
        };
        let name = line.person.name.clone();
        let Some(other) = self.others.iter_mut().find(|other| other.name == name) else {
            self.tell(&format!("{name} calls, and is not of this meeting"));
            line.set_patience(TIME_TO_HEAR_US);
            line.decline(&format!("{}: this meeting is without you", self.me)).ok(); // they may have left
            // A line that closes at once may lose what was said last. This meeting does not wait for them.
            thread::spawn(move || line.hang_up().ok());
            return Ok(());
        };
        // Each says who they are in this meeting, and how many words they have heard: the other says the rest. This one says it at once, whoever
        // else they wait for.
        let heard_count = u64::try_from(other.heard_count)?.to_be_bytes();
        let where_i_am = [&self.run[..], &other.run.unwrap_or_default(), &heard_count].concat();
        if line.say(WHERE, &where_i_am).is_ok() {
            // The last call of a person counts.
            other.line = Line::New(line, Instant::now() + TIME_TO_GO_ON);
        }
        Ok(())
    }

    fn open_if_new(&mut self, place: usize) -> Result<(), Box<dyn Error>> {
        let other = &mut self.others[place];
        let Line::New(line, end) = &mut other.line else { return Ok(()) };
        let away = Line::Away(Instant::now() + self.patience.to_come);
        let theirs = match line.hear_within(SHORT_TURN) {
            Ok(Some((word, theirs))) if word == WHERE => theirs,
            Ok(Some((word, _))) => {
                return Err(
                    format!("{}: they said {word:?} instead of {WHERE:?}", other.name).into()
                );
            }
            Ok(None) if Instant::now() < *end => return Ok(()),
            // Cut again already.
            Ok(None) => {
                other.line = away;
                return Ok(());
            }
            Err(error) if is_worth_another_call(&error) => {
                other.line = away;
                return Ok(());
            }
            Err(error) => return Err(ended(other.name, error)),
        };
        let unclear = || format!("{}: they do not say where they are", other.name);
        let (run, theirs) = theirs.split_first_chunk().ok_or_else(unclear)?;
        let (run_of_mine, heard_by_them) = theirs.split_first_chunk().ok_or_else(unclear)?;
        let heard_by_them = u64::from_be_bytes(heard_by_them.try_into().map_err(|_| unclear())?);

        let have_talked = !other.said.is_empty() || other.heard_count > 0;
        if have_talked && other.run.is_some_and(|known| known != *run) {
            return Err(StartedAgain(other.name.to_owned()).into());
        }
        if *run_of_mine != RunNumber::default() && *run_of_mine != self.run {
            // I am the one who started again. They know it now, and will be back.
            other.line = away;
            return Ok(());
        }
        let first = usize::try_from(heard_by_them).ok().filter(|first| *first <= other.said.len());
        let first = first.ok_or_else(unclear)?;
        other.run = Some(*run);
        if let Line::New(mut line, _) = replace(&mut other.line, away) {
            line.set_patience(self.patience.to_answer);
            other.line = Line::Open(line);
        }
        self.say_from(place, first)
    }

    /// Whoever has not heard our last word asks for it again, before we leave. The work is done for us: we do not wait long.
    fn say_goodbye(&mut self) {
        let patience = Patience { to_come: Duration::ZERO, ..self.patience };
        if let Err(error) = self.exchange_with(patience, LEAVING, |_| Ok(Vec::new())) {
            self.tell(&format!("{error}. We leave without them"));
        }
    }

    /// The others would wait for us to be back.
    fn say_that_we_stop(&mut self, why: &(dyn Error + 'static)) {
        // The one who stopped first is the one to ask.
        let first = why.downcast_ref::<Stopped>().map(|Stopped(words)| words.clone());
        let words = first.unwrap_or_else(|| format!("{} stopped, ask them why", self.me));
        let mut lines: Vec<&mut KnownPeer> = Vec::new();
        for other in &mut self.others {
            if let Line::Open(line) | Line::New(line, _) = &mut other.line {
                line.set_patience(TIME_TO_HEAR_US);
                line.decline(&words).ok(); // they may be gone
                lines.push(line);
            }
        }
        // A line that closes at once may lose what was said last: they close it, and soon.
        let end = Instant::now() + TIME_TO_HEAR_US;
        for line in lines {
            let left = || end.saturating_duration_since(Instant::now());
            while matches!(line.hear_within(left()), Ok(Some(_))) {}
        }
    }
}

impl<'meeting> Other<'meeting> {
    fn not_there_yet(name: &'meeting str, end: Instant) -> Self {
        Self {
            name,
            line: Line::Away(end),
            is_being_called: false,
            last_called: None,
            run: None,
            said: Vec::new(),
            heard_count: 0,
            heard: VecDeque::new(),
            has_left: false,
        }
    }
}

fn fresh_run_number() -> Result<RunNumber, Box<dyn Error>> {
    let mut number = RunNumber::default();
    getrandom::fill(&mut number)?;
    Ok(number)
}

/// The program of one of them stopped, and they are back: what we said to each other is worth nothing any more.
#[derive(Debug)]
struct StartedAgain(String);

impl Display for StartedAgain {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} started again", self.0)
    }
}

impl Error for StartedAgain {}

/// What one of the members said.
pub struct Heard {
    pub name: String,
    pub bytes: Vec<u8>,
}

impl Heard {
    /// For what always has the same length.
    pub fn exactly<const LENGTH: usize>(&self) -> Result<[u8; LENGTH], String> {
        let bytes = self.bytes.as_slice().try_into();
        bytes.map_err(|_| format!("{} did not say what was expected", self.name))
    }
}

/// Something went wrong for one of them, and all stop: these are the words of the first one.
#[derive(Debug)]
struct Stopped(String);

impl Display for Stopped {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for Stopped {}

fn ended(name: &str, error: CallError) -> Box<dyn Error> {
    match error {
        CallError::Declined(words) => Stopped(words).into(),
        error => format!("{name}: {error}").into(),
    }
}

enum Arrival {
    /// Somebody whom I called answered, or did not.
    Answered(String, Result<KnownPeer, CallError>),
    /// Somebody called me, and came in or not.
    Called(Result<KnownPeer, CallError>),
}

/// They may not have started yet. Somebody else who answers, or a refusal, ends it at once.
fn call_until_they_are_there(
    address: &str,
    purpose: &str,
    own_key: &SecretKey,
    person: &Person,
    end: Instant,
) -> Result<KnownPeer, CallError> {
    loop {
        let answered = call(address, purpose, own_key, person);
        let is_too_early = answered.as_ref().is_err_and(is_worth_another_call);
        if !is_too_early || Instant::now() >= end {
            return answered;
        }
        thread::sleep(TIME_BETWEEN_CALLS);
    }
}

/// Nobody answers yet, or the line is bad.
fn is_worth_another_call(error: &CallError) -> bool {
    matches!(error, CallError::Connection(_) | CallError::Silence) || error.is_a_cut()
}

/// Listens on the port of my own address, until the program ends.
fn answer_calls(address: &str, door: Door, sender: Sender<Arrival>) -> Result<(), String> {
    let (host, port) = address.rsplit_once(':').ok_or_else(|| {
        format!("{address}: an address is a computer and a port, 203.0.113.7:7521")
    })?;
    // Behind a router, the address that the others call is not one of this computer.
    let is_here_alone = host == "localhost" || host.starts_with("127.") || host == "[::1]";
    let listen_on = if is_here_alone { address.to_owned() } else { format!("0.0.0.0:{port}") };
    let listener =
        TcpListener::bind(&listen_on).map_err(|error| format!("{listen_on}: {error}"))?;
    thread::spawn(move || {
        serve(&listener, &Arc::new(door), move |_, caller| {
            sender.send(Arrival::Called(caller)).ok(); // the meeting may be over
        })
    });
    Ok(())
}
