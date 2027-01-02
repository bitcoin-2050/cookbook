//! A ZeroMQ connection between two programs that hold the same key. Nobody else reads it, nobody speaks in the place of one of
//! them, and what somebody recorded is of no use later: each call has keys of its own.
//!
//! The program that calls gives its name, and a call that its key seals. The other finds the key of that name in its folder,
//! and answers. From then on, each message is one sealed part between a DEALER and a ROUTER.
//!
//! TCP loses nothing and mixes nothing. So a message that is not the very next one was touched by somebody on the way, and the link
//! ends there, with an error that says so. And an end that has said all says goodbye: a conversation that somebody cut short is never
//! taken for one that is over.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cmp::Ordering;
use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv6Addr, Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as Order};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_timed_stream::TimedReader;
use bitcoin2050_zmtp::{
    FrameKind, FrameReader, Ping, ReadFrameError, SocketType, encode_message, shake_hands,
};

use crate::key_files::{new_key, read_key};
use crate::sealed::{ADDED_BYTES, Direction, KEY_BYTES, PairingKey, number_of};
use crate::session::{Answering, Calling, Heard, NotSaid, Random, Received};

/// What a stranger has to show their key, however slowly they send.
pub const TIME_TO_COME_IN: Duration = Duration::from_secs(5);
/// Someone who has read nothing for so long is let go.
const WRITE_PATIENCE: Duration = Duration::from_secs(10);
/// How many may be at the door at once. One more, and one of them goes: those who have a key take a few milliseconds, and strangers who say
/// nothing do not keep them out.
const MOST_STRANGERS: usize = 64;
/// How many lines one key may have open. A machine needs one, and a second one for a moment when the first was cut. Whoever steals a key takes no more
/// than these, and leaves the others their place.
pub const MOST_LINES_OF_ONE: usize = 16;
/// How long one line more waits for another one of its key to end by itself: many short calls at once take turns. Then the oldest gives way, since it may
/// be the dead line of a machine that is back.
pub const TIME_TO_TAKE_TURNS: Duration = Duration::from_secs(1);
/// How long a line that gives way may take to end.
const TIME_TO_GIVE_WAY: Duration = Duration::from_secs(3);
/// A name, a call and an answer are far below.
const LARGEST_GREETING_BYTES: usize = 256;
const LONGEST_NAME_BYTES: usize = 64;
/// Why the other end is told no. Of a longer reason, this much is said of its start and of its end: a path comes first, and what happened comes last.
const HALF_A_REASON_LETTERS: usize = 120;
const PAUSE_AFTER_A_FAILED_CALL: Duration = Duration::from_millis(100);
/// Between two reports of the same refusal. Somebody who calls without end would fill the disk with them.
const TIME_BETWEEN_REPORTS: Duration = Duration::from_secs(60);
/// How many ends of the lines of one key are reported in that time: each says why, and a thief who comes and goes would fill the disk too.
const MOST_ENDS_REPORTED: u32 = 20;
const KEY_ENDING: &str = "key";
/// A key that is taken away ends its line within this. Between two looks, messages do not open its file: that takes longer than to seal one, and
/// a hundred times longer where an antivirus reads each file that is opened.
const TIME_BETWEEN_LOOKS_AT_A_KEY: Duration = Duration::from_millis(100);
/// Before what is said, in what is sealed: the kind of word, and when it was said.
const WORD_BYTES: usize = 1;
const TIME_BYTES: usize = 8;

/// Where the link says who was refused, who is gone, and why: a log, a screen.
pub type Report = Arc<dyn Fn(String) + Send + Sync>;

/// What both programs agree on.
#[derive(Clone)]
pub struct Line {
    /// The name of the service, with its version. A call made for another service is refused, even with a good key.
    pub purpose: &'static str,
    /// The largest message, with its parts. A larger one is refused before it leaves.
    pub largest_bytes: usize,
    /// An end that was not heard for so long is gone. Each link says that it is there three times as often, by itself.
    pub longest_silence: Duration,
    /// A link whose messages come later than this ends: whoever holds the cable could keep each of them back a little more than the one
    /// before, and show you the world of last night. Give more to a line that carries large files.
    pub longest_delay: Duration,
    pub report: Report,
}

/// One end of a connection. The connection ends with it.
pub struct Link {
    reader: FrameReader<Until>,
    /// That of the message that comes next: any other one was touched on the way.
    next_number: u32,
    state: State,
    /// Since when we wait for the message that comes next.
    waiting_since: Option<Instant>,
    longest_silence: Duration,
    delays: Delays,
    speaker: Speaker,
    /// The thread that says that we are here ends with this.
    signs: Option<Sender<()>>,
}

/// How late the messages come. The clocks of the two ends do not say the same time, and need not: the message that came the fastest says
/// what the difference is.
struct Delays {
    longest: Duration,
    /// Between the time that the other end gives and ours, in milliseconds, for the message that came the fastest.
    least: Option<i128>,
    /// What we did ourselves while messages waited at our door, since the last one that came in time: this is not the fault of the line.
    busy: Duration,
    left_at: Instant,
}

impl Delays {
    /// Whether this message comes in time.
    fn is_in_time(&mut self, said_at: u64, now: Duration) -> bool {
        let difference = now.as_millis().cast_signed() - i128::from(said_at);
        let least = self.least.map_or(difference, |least| least.min(difference));
        self.least = Some(least);
        let delay = Duration::from_millis(u64::try_from(difference - least).unwrap_or(u64::MAX));
        if delay <= self.longest {
            self.busy = Duration::ZERO;
        }
        delay <= self.longest + self.busy
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Open,
    /// The other end has said goodbye: everything that it said has come.
    Over,
    /// Cut, or touched on the way: nothing that comes is taken any more.
    Broken,
}

/// What speaks on a link. Clone it for another thread: whole messages leave, one after the other.
#[derive(Clone)]
pub struct Speaker(Arc<Shared>);

struct Shared {
    end: Mutex<End>,
    hand: Mutex<Hand>,
    /// The times that we say, and those that we hear, count from there.
    began: Instant,
    /// The same connection, to cut it while somebody writes.
    connection: Connection,
    largest_bytes: usize,
    /// At the door only: the key of the one who called.
    key_file: Option<KeyFile>,
    /// At the door only, once they are let in. It comes last: the connection is closed when it goes.
    place: OnceLock<Place>,
}

/// Once this file is gone, or another key is in its place, whoever came in with it is out.
struct KeyFile {
    path: PathBuf,
    /// What [`PairingKey::mark`] says of the key. The date of the file would not do: a disk counts time by steps, of a
    /// few thousandths of a second on Linux, and a key made at once in the place of a stolen one can have the same.
    mark: Option<[u8; KEY_BYTES]>,
    /// When the key was last seen there. `None` once it was not: every thread of the line then hears the reason.
    seen_at: Mutex<Option<Instant>>,
}

impl KeyFile {
    /// The key was read just now.
    fn just_read(path: PathBuf, mark: Option<[u8; KEY_BYTES]>) -> Self {
        Self { path, mark, seen_at: Mutex::new(Some(Instant::now())) }
    }

    fn holds_the_same_key(&self) -> bool {
        let mut seen_at = self.seen_at.lock().unwrap_or_else(PoisonError::into_inner);
        if seen_at.is_some_and(|time| time.elapsed() < TIME_BETWEEN_LOOKS_AT_A_KEY) {
            return true;
        }
        let mark_now = read_key(&self.path).ok().and_then(|key| key.mark());
        let is_the_same = mark_now.is_some() && mark_now == self.mark;
        *seen_at = is_the_same.then(Instant::now);
        is_the_same
    }
}

struct Hand {
    stream: Arc<TcpStream>,
    /// We have said goodbye: nothing comes after it.
    has_left: bool,
}

enum End {
    Calling(Calling),
    Answering(Answering),
}

/// The byte that comes after the time, in what is sealed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Word {
    StillHere = 0,
    Message = 1,
    Goodbye = 2,
    /// Goodbye, and why.
    No = 3,
}

enum Said {
    StillHere,
    Message(Vec<Vec<u8>>),
    Goodbye,
    No(String),
}

/// Why a link is not made, or ends.
#[derive(Debug)]
pub enum LinkError {
    /// Nobody answers at this address.
    Unreachable(String),
    /// Something else than ZeroMQ is at the other end, or the system has a trouble with the connection.
    Connection(ReadFrameError),
    /// The connection ended without a goodbye: the other program was stopped, or somebody cut the line.
    Cut,
    /// Not even a sign of life came.
    Silent,
    /// The other end is there, and has said nothing in the time that `hear_within` gives it. The link goes on.
    NothingSaid,
    /// It has said goodbye.
    HungUp,
    /// It says no, and why.
    Declined(String),
    /// This is not what the other end sealed.
    Changed,
    CameTwice,
    /// The next message is not there, and a later one is.
    OneIsMissing,
    /// They all come, and later and later.
    Late,
    /// The other end closed the door on us. This is our name.
    NotLetIn(String),
    /// Somebody else answers in the place of the one that we called.
    NotTheOtherEnd,
    /// No key of this name is in the folder.
    Stranger(String),
    /// The name is right, and the key is not.
    WrongKey(String),
    /// The name and the key are right, and this call was already made one day: who sends it cannot go on.
    Recorded(String),
    /// The name and the key are right, and the call is for another program.
    AnotherService {
        name: String,
        called: String,
        here: &'static str,
    },
    /// The key of this name was taken away.
    TakenAway(String),
    /// The key of this name has all its lines, and none of them ends.
    NoPlaceLeft(String),
    /// The other end would refuse it, and hang up.
    TooLong {
        bytes: usize,
        most_bytes: usize,
    },
    /// What this end needs: a key that can be read, a random number.
    Here(String),
}

impl fmt::Display for LinkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(address_and_reason) => formatter.write_str(address_and_reason),
            Self::Connection(ReadFrameError::Stream(error)) => write!(formatter, "{error}"),
            Self::Connection(ReadFrameError::Refused(error)) => write!(formatter, "{error}"),
            Self::Cut => formatter.write_str("the line was cut"),
            Self::Silent => formatter.write_str("it no longer answers"),
            Self::NothingSaid => formatter.write_str("nothing came in time"),
            Self::HungUp => formatter.write_str("it hung up"),
            Self::Declined(reason) => write!(formatter, "the other end says no: {reason}"),
            Self::Changed => formatter
                .write_str("a message was changed on the way, or is not from the other end"),
            Self::CameTwice => formatter.write_str("a message came twice"),
            Self::OneIsMissing => formatter.write_str("a message was taken on the way"),
            Self::Late => formatter
                .write_str("the messages come late: the line is slow, or somebody keeps them back"),
            Self::NotLetIn(name) => write!(
                formatter,
                "it did not let us in: is {name}.{KEY_ENDING} in its folder, the same as ours? The other end wrote why"
            ),
            Self::NotTheOtherEnd => formatter.write_str("who answers does not have our key"),
            Self::Stranger(name) => write!(formatter, "nobody here is called {name:?}"),
            Self::WrongKey(name) => write!(formatter, "this is not the key of {name}"),
            Self::Recorded(name) => write!(formatter, "somebody sends an old call of {name} again"),
            Self::AnotherService { name, called, here } => write!(
                formatter,
                "{name} has the right key, and calls {called:?}, when this is {here:?}: is it the right address?"
            ),
            Self::TakenAway(name) => write!(formatter, "the key of {name} was taken away"),
            Self::NoPlaceLeft(name) => {
                write!(
                    formatter,
                    "{name} has {MOST_LINES_OF_ONE} lines open, and none of them ends"
                )
            }
            Self::TooLong { bytes, most_bytes } => {
                write!(formatter, "a message of {bytes} bytes, above the limit of {most_bytes}")
            }
            Self::Here(reason) => formatter.write_str(reason),
        }
    }
}

impl Error for LinkError {}

impl LinkError {
    /// Whether another call may go better: the line was cut, or nobody is there yet. The others are the same however often one calls.
    pub fn may_pass(&self) -> bool {
        !matches!(self, Self::Declined(_) | Self::TooLong { .. } | Self::Here(_))
    }
}

impl From<ReadFrameError> for LinkError {
    fn from(error: ReadFrameError) -> Self {
        match error {
            ReadFrameError::Stream(error) => error.into(),
            refused @ ReadFrameError::Refused(_) => Self::Connection(refused),
        }
    }
}

/// Each system has its own word for it.
fn is_a_silence(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

impl From<io::Error> for LinkError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            _ if is_a_silence(&error) => Self::Silent,
            // Each system has its own word for it.
            io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::NotConnected
            | io::ErrorKind::BrokenPipe => Self::Cut,
            _ => Self::Connection(error.into()),
        }
    }
}

/// Makes the key of a person or of a machine. Copy the file there, and keep it here: its name says whose it is.
pub fn new_key_for(folder: &str, name: &str) -> Result<String, Box<dyn Error>> {
    if !is_a_name(name) {
        return Err(format!("{name:?}: a name takes letters, digits, - and _").into());
    }
    std::fs::create_dir_all(folder).map_err(|error| format!("{folder}: {error}"))?;
    let path = key_file_of(Path::new(folder), name);
    new_key(&path)?;
    Ok(format!("{}: copy it to {name}, and keep it here", path.display()))
}

/// Opens the door. A key must be there for each of those who may come in.
pub fn listen_on(address: &str, keys: &Path) -> Result<TcpListener, Box<dyn Error>> {
    if !keys.is_dir() {
        return Err(format!("{}: no such folder: make a key first", keys.display()).into());
    }
    let listener = TcpListener::bind(address).map_err(|error| match error.kind() {
        io::ErrorKind::InvalidInput => {
            format!("{address}: give an address and a port, as in 0.0.0.0:7100")
        }
        _ => format!("{address}: {error}"),
    });
    Ok(listener?)
}

/// It comes from outside: `../../` in it would leave the folder.
pub fn is_a_name(name: &str) -> bool {
    let is_good = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    (1..=LONGEST_NAME_BYTES).contains(&name.len()) && name.bytes().all(is_good)
}

fn key_file_of(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.{KEY_ENDING}"))
}

impl Line {
    /// Whether a message may leave. Ask before you keep one for later: a message that is too long would stand in front of the others for ever.
    pub fn check(&self, parts: &[&[u8]]) -> Result<(), LinkError> {
        check_length(encode_message(parts).len(), self.largest_bytes)
    }

    /// Calls the program at `address`, that has this key too. The name of the file is the one that we give there. Once this gives a
    /// link, we are let in.
    pub fn call(&self, address: &str, key_file: &Path) -> Result<Link, LinkError> {
        let key = read_key(key_file).map_err(|error| LinkError::Here(error.to_string()))?;
        let name = key_file.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
        let stream = Until::new(Connection::new(connect(address)?), TIME_TO_COME_IN)?;
        self.come_in(stream, name, key).map_err(|error| match error {
            LinkError::Cut => LinkError::NotLetIn(name.to_owned()),
            other => other,
        })
    }

    fn come_in(&self, mut stream: Until, name: &str, key: PairingKey) -> Result<Link, LinkError> {
        let mut calling = Calling::new(key, Direction::FromDevice);
        let call = calling.call(random()?, self.purpose.as_bytes());
        let call = call.ok_or_else(|| LinkError::Here("this call cannot be sealed".to_owned()))?;
        shake_hands(&mut stream, SocketType::Dealer)?;
        stream.write_all(&encode_message(&[name.as_bytes(), &call]))?;
        let mut answers = FrameReader::new(&mut stream, LARGEST_GREETING_BYTES);
        let answer = answers.next_message()?.ok_or(LinkError::Cut)?;
        match answer.first().map(|answer| calling.open(answer)) {
            Some(Ok(Heard::Ready)) => {}
            _ => return Err(LinkError::NotTheOtherEnd),
        }

        let mut link = self.link(stream, End::Calling(calling), None);
        // Our first message shows that this call is not an old one, sent again. Then they are here for us, or say why not.
        link.speaker.still_here()?;
        match link.next_said()? {
            Said::StillHere => link.stay(),
            Said::No(reason) => {
                link.end_after_theirs();
                Err(LinkError::Declined(reason))
            }
            _ => Err(LinkError::NotTheOtherEnd),
        }
    }

    /// Lets in those whose key is in the folder, a thread for each, for ever. When `talk` comes back, the link says goodbye, or why it
    /// ends.
    pub fn serve<Talk>(&self, listener: &TcpListener, keys: &Path, talk: Talk) -> !
    where
        Talk: Fn(&str, &mut Link) -> Result<(), Box<dyn Error>> + Send + Sync + 'static,
    {
        let (talk, door) = (Arc::new(talk), Arc::new(Door::default()));
        if let Ok(address) = listener.local_addr() {
            (self.report)(format!("waiting at {address}"));
        }
        let mut number = 0_u64;
        loop {
            number += 1;
            let (stream, address) = match listener.accept() {
                Ok(caller) => caller,
                Err(error) => {
                    door.tell(&self.report, |told| told.call_not_taken(&error, Instant::now()));
                    thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
                    continue;
                }
            };
            let stream = Connection::new(stream);
            door.strangers.add(number, address.ip(), stream.clone());
            let (line, keys) = (self.clone(), keys.to_owned());
            let (talk, theirs) = (Arc::clone(&talk), Arc::clone(&door));
            let welcomed = thread::Builder::new().spawn(move || {
                let let_in = line.let_in(stream, number, &keys, &theirs.lines);
                theirs.strangers.remove(number);
                match let_in {
                    Err(error) => {
                        theirs.tell(&line.report, |told| told.refusal(&error, Instant::now()));
                    }
                    Ok((name, link)) => line.talk_with(&name, link, &theirs, &*talk),
                }
            });
            if let Err(error) = welcomed {
                door.strangers.remove(number); // the system gives no more threads: they call again
                door.tell(&self.report, |told| told.call_not_taken(&error, Instant::now()));
                thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
            }
        }
    }

    fn talk_with<Talk>(&self, name: &str, mut link: Link, door: &Door, talk: &Talk)
    where
        Talk: Fn(&str, &mut Link) -> Result<(), Box<dyn Error>>,
    {
        let ended = talk(name, &mut link).and_then(|()| Ok(link.hang_up()?));
        let Err(error) = ended else { return };
        if link.gave_way() {
            return door.tell(&self.report, |told| told.one_line_too_many(name, Instant::now()));
        }
        door.tell(&self.report, |told| told.end(name, &*error, Instant::now()));
        // It is our answer to what they said: they read why. When the line is at fault, they call again.
        if !error.is::<LinkError>() {
            link.decline(&error.to_string()).ok();
        }
    }

    fn let_in(
        &self,
        stream: Connection,
        number: u64,
        keys: &Path,
        lines: &Arc<OpenLines>,
    ) -> Result<(String, Link), LinkError> {
        let mut stream = Until::new(stream, TIME_TO_COME_IN)?;
        shake_hands(&mut stream, SocketType::Router)?;
        let mut calls = FrameReader::new(&mut stream, LARGEST_GREETING_BYTES);
        let greeting = calls.next_message()?.ok_or(LinkError::Cut)?;
        let [name, call] = greeting.as_slice() else {
            return Err(LinkError::Stranger("somebody who says no name".to_owned()));
        };
        let name = String::from_utf8_lossy(name).into_owned();
        let path = key_file_of(keys, &name);
        if !is_a_name(&name) || !path.exists() {
            return Err(LinkError::Stranger(name));
        }
        let key = read_key(&path).map_err(|error| LinkError::Here(error.to_string()))?;
        let mark = key.mark();
        let mut answering = Answering::new(key, Direction::ToDevice);
        let Ok(Received::Call { answer, words }) = answering.open(call, &random()?) else {
            return Err(LinkError::WrongKey(name));
        };
        stream.write_all(&encode_message(&[&answer]))?;

        let key_file = Some(KeyFile::just_read(path, mark));
        let mut link = self.link(stream, End::Answering(answering), key_file);
        // Until they say something under the new keys, this may be an old call that somebody sends again.
        match link.next_said() {
            Ok(Said::StillHere) => {}
            Err(LinkError::Changed) => return Err(LinkError::Recorded(name)),
            Err(error) => return Err(error),
            Ok(_) => return Err(LinkError::NotTheOtherEnd),
        }
        if words != self.purpose.as_bytes() {
            let called = String::from_utf8_lossy(&words).into_owned();
            let error = LinkError::AnotherService { name, called, here: self.purpose };
            link.decline(&error.to_string()).ok(); // they may be gone already
            return Err(error);
        }
        // Some disks give `ana.key` to whoever asks for `ANA.key`: one key would have as many names, and as many times its lines.
        if !is_written_so(keys, &name) {
            return Err(LinkError::Stranger(name));
        }
        // Until now they are among the strangers, who have places of their own.
        let place = lines.take(&name, number, &link.speaker.0.connection)?;
        link.speaker.0.place.get_or_init(|| place);
        Ok((name, link.stay()?))
    }

    fn link(&self, stream: Until, end: End, key_file: Option<KeyFile>) -> Link {
        // The answer to the call held the first message of the end that answers.
        let next_number = u32::from(matches!(end, End::Calling(_)));
        let shared = Shared {
            end: Mutex::new(end),
            hand: Mutex::new(Hand { stream: Arc::clone(&stream.connection.tcp), has_left: false }),
            began: Instant::now(),
            connection: stream.connection.clone(),
            largest_bytes: self.largest_bytes,
            key_file,
            place: OnceLock::new(),
        };
        Link {
            reader: FrameReader::new(
                stream,
                WORD_BYTES + TIME_BYTES + self.largest_bytes + ADDED_BYTES,
            ),
            next_number,
            state: State::Open,
            waiting_since: None,
            longest_silence: self.longest_silence,
            delays: Delays {
                longest: self.longest_delay,
                least: None,
                busy: Duration::ZERO,
                left_at: Instant::now(),
            },
            speaker: Speaker(Arc::new(shared)),
            signs: None,
        }
    }
}

/// What all the lines of one door share. Those who have shown no key take no place from those who have, and one key takes none from another.
#[derive(Default)]
struct Door {
    strangers: Strangers,
    lines: Arc<OpenLines>,
    reported: Mutex<Reported>,
}

impl Door {
    fn tell(&self, report: &Report, words: impl FnOnce(&mut Reported) -> Option<String>) {
        let words = words(&mut self.reported.lock().unwrap_or_else(PoisonError::into_inner));
        // The others do not wait for a slow disk: the lock is free by now.
        if let Some(words) = words {
            report(words);
        }
    }
}

/// What was reported in the last minute. The same thing without end would hide the others.
#[derive(Default)]
pub struct Reported(HashMap<String, Count>);

struct Count {
    since: Instant,
    reported: u32,
    kept_back: u64,
}

impl Reported {
    /// What to report of somebody who was not let in, unless the same was reported a moment ago.
    pub fn refusal(&mut self, error: &LinkError, now: Instant) -> Option<String> {
        let words = error.to_string();
        let kind = match error {
            // It takes the name of a key that is here, so there are few of them.
            LinkError::WrongKey(_)
            | LinkError::Recorded(_)
            | LinkError::AnotherService { .. }
            | LinkError::NoPlaceLeft(_)
            | LinkError::Here(_) => words.clone(),
            // A stranger gives any name, or noise: they are all the same.
            _ => String::new(),
        };
        self.unless_repeated(kind, 1, format!("not let in, {words}"), now)
    }

    pub fn end(&mut self, name: &str, error: &dyn Error, now: Instant) -> Option<String> {
        let words = format!("{name} is gone");
        self.unless_repeated(words.clone(), MOST_ENDS_REPORTED, format!("{words}: {error}"), now)
    }

    fn one_line_too_many(&mut self, name: &str, now: Instant) -> Option<String> {
        let words = format!("{name} has {MOST_LINES_OF_ONE} lines open, and its oldest one ends");
        self.unless_repeated(words.clone(), 1, words, now)
    }

    /// The system allows no more open files, for example: whoever calls waits outside.
    fn call_not_taken(&mut self, error: &io::Error, now: Instant) -> Option<String> {
        let words = format!("a call could not be taken: {error}");
        self.unless_repeated(words.clone(), 1, words, now)
    }

    fn unless_repeated(
        &mut self,
        kind: String,
        most: u32,
        words: String,
        now: Instant,
    ) -> Option<String> {
        let none = Count { since: now, reported: 0, kept_back: 0 };
        let count = self.0.entry(kind).or_insert(none);
        if now.duration_since(count.since) >= TIME_BETWEEN_REPORTS {
            (count.since, count.reported) = (now, 0);
        }
        if count.reported == most {
            count.kept_back += 1;
            return None;
        }
        count.reported += 1;
        Some(match std::mem::take(&mut count.kept_back) {
            0 => words,
            1 => format!("{words}, and 1 other since the last report"),
            others => format!("{words}, and {others} others since the last report"),
        })
    }
}

/// The lines of those who were let in, by the name of their key, the oldest first.
#[derive(Default)]
struct OpenLines {
    by_name: Mutex<HashMap<String, Vec<OpenLine>>>,
    one_ended: Condvar,
}

struct OpenLine {
    number: u64,
    connection: Connection,
    gives_way: bool,
}

/// One of the lines of a key, until this goes, with the last thread that holds the line.
struct Place {
    lines: Arc<OpenLines>,
    name: String,
    number: u64,
}

impl OpenLines {
    /// A place for one line more. When its key has them all, and none ends by itself, the oldest one gives way.
    fn take(
        self: &Arc<Self>,
        name: &str,
        number: u64,
        connection: &Connection,
    ) -> Result<Place, LinkError> {
        let has_them_all = |by_name: &mut HashMap<String, Vec<OpenLine>>| {
            by_name.get(name).is_some_and(|lines| lines.len() >= MOST_LINES_OF_ONE)
        };
        let wait = |by_name, patience| {
            let waited = self.one_ended.wait_timeout_while(by_name, patience, has_them_all);
            waited.unwrap_or_else(PoisonError::into_inner).0
        };
        let mut by_name = wait(self.lock(), TIME_TO_TAKE_TURNS);
        if has_them_all(&mut by_name) {
            let mut lines = by_name.get_mut(name).into_iter().flatten();
            if let Some(oldest) = lines.find(|line| !line.gives_way) {
                oldest.gives_way = true;
                oldest.connection.cut();
            }
            by_name = wait(by_name, TIME_TO_GIVE_WAY);
        }
        if has_them_all(&mut by_name) {
            return Err(LinkError::NoPlaceLeft(name.to_owned()));
        }
        let line = OpenLine { number, connection: connection.clone(), gives_way: false };
        by_name.entry(name.to_owned()).or_default().push(line);
        Ok(Place { lines: Arc::clone(self), name: name.to_owned(), number })
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Vec<OpenLine>>> {
        self.by_name.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Place {
    /// Whether another line of the same key took it.
    fn is_given_away(&self) -> bool {
        let by_name = self.lines.lock();
        let mut lines = by_name.get(&self.name).into_iter().flatten();
        lines.any(|line| line.number == self.number && line.gives_way)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut by_name = self.lines.lock();
        if let Some(lines) = by_name.get_mut(&self.name) {
            lines.retain(|line| line.number != self.number);
            if lines.is_empty() {
                by_name.remove(&self.name);
            }
        }
        drop(by_name);
        self.lines.one_ended.notify_all();
    }
}

/// Those who have not shown a key yet, the first to come first.
#[derive(Default)]
struct Strangers(Mutex<Vec<Stranger>>);

struct Stranger {
    number: u64,
    place: IpAddr,
    stream: Connection,
}

impl Strangers {
    fn add(&self, number: u64, address: IpAddr, stream: Connection) {
        let mut strangers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if strangers.len() == MOST_STRANGERS {
            let places: Vec<IpAddr> = strangers.iter().map(|stranger| stranger.place).collect();
            let last = strangers.remove(who_gives_way(&places));
            last.stream.cut();
        }
        strangers.push(Stranger { number, place: place_of(address), stream });
    }

    fn remove(&self, number: u64) {
        let mut strangers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        strangers.retain(|stranger| stranger.number != number);
    }
}

/// One subscriber has all the addresses that share the first 64 bits of an IPv6 one.
pub fn place_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => Ipv6Addr::from_bits(address.to_bits() >> 64 << 64).into(),
        address @ IpAddr::V4(_) => address,
    }
}

/// The first to come of the place that has the most of them: who opens lines by hundreds and says nothing pushes out their own.
pub fn who_gives_way(places: &[IpAddr]) -> usize {
    let lines_of = |place: IpAddr| places.iter().filter(|other| **other == place).count();
    let most = places.iter().map(|place| lines_of(*place)).max().unwrap_or(0);
    places.iter().position(|place| lines_of(*place) == most).unwrap_or(0)
}

impl Link {
    pub fn speaker(&self) -> Speaker {
        self.speaker.clone()
    }

    pub fn say(&self, parts: &[&[u8]]) -> Result<(), LinkError> {
        self.speaker.say(parts)
    }

    /// The next message, in its parts, however long it takes: the other end is there, or this is an error. `None` when it has said
    /// goodbye. Until then, no message is missing, and none came twice: at the first one that somebody touched on the way, this is an
    /// error, and the link is over. Call again, and go on from what the other end has.
    pub fn hear(&mut self) -> Result<Option<Vec<Vec<u8>>>, LinkError> {
        self.hear_until(None)
    }

    /// The same, for who does not wait longer than this.
    pub fn hear_within(&mut self, time: Duration) -> Result<Option<Vec<Vec<u8>>>, LinkError> {
        self.hear_until(Some(Instant::now() + time))
    }

    /// Says goodbye, and waits for that of the other end: then all that we said has come to it. What it was saying meanwhile is not
    /// kept: `hear` it before, if it counts.
    pub fn hang_up(&mut self) -> Result<(), LinkError> {
        self.leave(Word::Goodbye, "")
    }

    /// Ends the conversation too, and says why.
    pub fn decline(&mut self, reason: &str) -> Result<(), LinkError> {
        self.leave(Word::No, &without_its_middle(reason))
    }

    /// Whether another line of the same key took the place of this one.
    fn gave_way(&self) -> bool {
        self.speaker.0.place.get().is_some_and(Place::is_given_away)
    }

    fn leave(&mut self, word: Word, reason: &str) -> Result<(), LinkError> {
        match (self.state, word) {
            (State::Over, _) => return Ok(()),
            // A goodbye says that we heard everything: they would believe it.
            (State::Broken, Word::Goodbye) => return Err(LinkError::Cut),
            _ => self.speaker.0.send(word, reason.as_bytes())?,
        }
        let limit = Instant::now() + self.longest_silence;
        while self.hear_until(Some(limit))?.is_some() {}
        Ok(())
    }

    fn hear_until(&mut self, limit: Option<Instant>) -> Result<Option<Vec<Vec<u8>>>, LinkError> {
        self.delays.busy += self.delays.left_at.elapsed();
        let heard = self.hear_next(limit);
        self.delays.left_at = Instant::now();
        heard
    }

    fn hear_next(&mut self, limit: Option<Instant>) -> Result<Option<Vec<Vec<u8>>>, LinkError> {
        loop {
            match self.state {
                State::Open => {}
                State::Over => return Ok(None),
                State::Broken => return Err(LinkError::Cut),
            }
            let gone_at =
                *self.waiting_since.get_or_insert_with(Instant::now) + self.longest_silence;
            self.reader.stream_mut().end = limit.map_or(gone_at, |limit| limit.min(gone_at));
            match self.next_said() {
                Ok(Said::StillHere) => {}
                Ok(Said::Message(parts)) => return Ok(Some(parts)),
                Ok(Said::Goodbye) => self.end_after_theirs(),
                Ok(Said::No(reason)) => {
                    self.end_after_theirs();
                    return Err(LinkError::Declined(reason));
                }
                Err(LinkError::Silent) if limit.is_some_and(|limit| limit < gone_at) => {
                    return Err(LinkError::NothingSaid);
                }
                Err(error) => {
                    self.state = State::Broken;
                    // Another thread, that speaks, may have seen that the key is gone, and cut the line.
                    return Err(self.speaker.0.check_key().err().unwrap_or(error));
                }
            }
            self.waiting_since = None;
        }
    }

    /// The other end waits for our goodbye, or has it already.
    fn end_after_theirs(&mut self) {
        self.state = State::Over;
        self.speaker.0.send(Word::Goodbye, b"").ok();
    }

    /// What comes next, when it is what the other end said next.
    fn next_said(&mut self) -> Result<Said, LinkError> {
        let sealed = self.next_sealed()?.ok_or(LinkError::Cut)?;
        self.speaker.0.check_key()?;
        let number = number_of(&sealed).map_err(|_| LinkError::Changed)?;
        match number.cmp(&self.next_number) {
            Ordering::Less => return Err(LinkError::CameTwice),
            Ordering::Greater => return Err(LinkError::OneIsMissing),
            Ordering::Equal => {}
        }
        // The seal covers the number too: it is the true one.
        let content = self.speaker.0.end()?.open(&sealed, &random()?)?;
        self.next_number += 1;
        let (said_at, content) = content.split_first_chunk().ok_or(LinkError::NotTheOtherEnd)?;
        let now = self.speaker.0.began.elapsed();
        if !self.delays.is_in_time(u64::from_le_bytes(*said_at), now) {
            return Err(LinkError::Late);
        }
        said_in(content)
    }

    /// The next part that comes, as it is. ZeroMQ programs ask now and then whether we are there. Nothing seals that: it does not show
    /// that the other end is there.
    fn next_sealed(&mut self) -> Result<Option<Vec<u8>>, LinkError> {
        while let Some(frame) = self.reader.next_frame()? {
            if frame.kind != FrameKind::Command {
                return Ok(Some(frame.body.to_vec()));
            }
            if let Ok(Some(ping)) = Ping::parse(frame.kind, frame.body) {
                (&*lock(&self.speaker.0.hand)?.stream).write_all(&ping.pong())?;
            }
            if Instant::now() > self.reader.stream_mut().end {
                return Err(LinkError::Silent);
            }
        }
        Ok(None)
    }

    /// From now on, says that we are here, whatever the program does meanwhile. The first time now: the other end waits for it, and the
    /// program may speak at once.
    fn stay(mut self) -> Result<Self, LinkError> {
        self.speaker.still_here()?;
        let (here, gone) = channel();
        let (speaker, pause) = (self.speaker(), self.longest_silence / 3);
        let saying = thread::Builder::new().spawn(move || {
            while gone.recv_timeout(pause) == Err(RecvTimeoutError::Timeout)
                && speaker.still_here().is_ok()
            {}
        });
        saying.map_err(|error| no_thread(&error))?;
        self.signs = Some(here);
        Ok(self)
    }
}

impl Drop for Link {
    /// Whatever the other threads do with it.
    fn drop(&mut self) {
        self.speaker.cut();
    }
}

impl Speaker {
    /// Seals a message and sends it. It left, and that is all that this says: what must arrive waits for an answer.
    pub fn say(&self, parts: &[&[u8]]) -> Result<(), LinkError> {
        self.0.send(Word::Message, &encode_message(parts))
    }

    /// Speaks in a thread of its own, for a program that listens in this one. The link ends when `tell` does.
    pub fn speak(
        self,
        tell: impl FnOnce(&Self) -> Result<(), LinkError> + Send + 'static,
    ) -> Result<(), LinkError> {
        let speaking = thread::Builder::new().spawn(move || {
            // After a goodbye, the other thread waits for theirs.
            if !matches!(tell(&self), Err(LinkError::HungUp)) {
                self.cut();
            }
        });
        speaking.map(|_| ()).map_err(|error| no_thread(&error))
    }

    /// Says nothing. An error means that the link is over, for a thread that has had nothing to say for a while.
    pub fn still_here(&self) -> Result<(), LinkError> {
        self.0.send(Word::StillHere, b"")
    }

    /// Ends the link at once, without a goodbye.
    pub fn cut(&self) {
        self.0.connection.cut();
    }
}

impl Shared {
    fn send(&self, word: Word, content: &[u8]) -> Result<(), LinkError> {
        self.check_key()?;
        check_length(content.len(), self.largest_bytes)?;
        // Held from the seal to the last byte, so that the messages leave in the order of their numbers.
        let mut hand = lock(&self.hand)?;
        if hand.has_left {
            return Err(LinkError::HungUp);
        }
        hand.has_left = matches!(word, Word::Goodbye | Word::No);
        let said_at = u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX);
        let sealed =
            self.end()?.seal(&[&said_at.to_le_bytes()[..], &[word as u8], content].concat())?;
        (&*hand.stream).write_all(&encode_message(&[&sealed])).map_err(|error| {
            // Half of a message may have left: nothing can come after it.
            self.connection.cut();
            error.into()
        })
    }

    fn end(&self) -> Result<MutexGuard<'_, End>, LinkError> {
        lock(&self.end)
    }

    fn check_key(&self) -> Result<(), LinkError> {
        let Some(key_file) = &self.key_file else { return Ok(()) };
        if key_file.holds_the_same_key() {
            return Ok(());
        }
        let name = key_file.path.file_stem().unwrap_or_default().to_string_lossy();
        Err(LinkError::TakenAway(name.into_owned()))
    }
}

impl End {
    fn seal(&mut self, content: &[u8]) -> Result<Vec<u8>, LinkError> {
        let sealed = match self {
            Self::Calling(end) => end.seal(content),
            Self::Answering(end) => end.seal(content),
        };
        sealed.map_err(|reason| match reason {
            NotSaid::NoSession => LinkError::Here("nobody is let in yet".to_owned()),
            NotSaid::KeyWornOut => LinkError::Here("four billion messages: call again".to_owned()),
        })
    }

    fn open(&mut self, sealed: &[u8], random: &Random) -> Result<Vec<u8>, LinkError> {
        let opened = match self {
            Self::Calling(end) => match end.open(sealed) {
                Ok(Heard::Message(content)) => Some(content),
                _ => None,
            },
            Self::Answering(end) => match end.open(sealed, random) {
                Ok(Received::Message { content, .. }) => Some(content),
                // The other one is the call that opened this link, sent again.
                _ => None,
            },
        };
        opened.ok_or(LinkError::Changed)
    }
}

fn without_its_middle(reason: &str) -> String {
    let letters: Vec<char> = reason.chars().collect();
    if letters.len() <= 2 * HALF_A_REASON_LETTERS {
        return reason.to_owned();
    }
    let start: String = letters[..HALF_A_REASON_LETTERS].iter().collect();
    let end: String = letters[letters.len() - HALF_A_REASON_LETTERS..].iter().collect();
    format!("{start} … {end}")
}

fn check_length(bytes: usize, most_bytes: usize) -> Result<(), LinkError> {
    if bytes > most_bytes { Err(LinkError::TooLong { bytes, most_bytes }) } else { Ok(()) }
}

/// Whether a key has this name to the letter.
fn is_written_so(folder: &Path, name: &str) -> bool {
    let wanted = key_file_of(folder, name);
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    files.map(|file| file.file_name()).any(|file| Some(file.as_os_str()) == wanted.file_name())
}

fn no_thread(error: &io::Error) -> LinkError {
    LinkError::Here(format!("the system gives no thread: {error}"))
}

fn lock<Shared>(shared: &Mutex<Shared>) -> Result<MutexGuard<'_, Shared>, LinkError> {
    shared.lock().map_err(|_| LinkError::Here("a thread stopped".to_owned()))
}

fn said_in(content: &[u8]) -> Result<Said, LinkError> {
    let (word, content) = content.split_first().ok_or(LinkError::NotTheOtherEnd)?;
    let known = [Word::StillHere, Word::Message, Word::Goodbye, Word::No];
    match known.into_iter().find(|known| *known as u8 == *word) {
        Some(Word::StillHere) => Ok(Said::StillHere),
        Some(Word::Message) => Ok(Said::Message(parts_of(content)?)),
        Some(Word::Goodbye) => Ok(Said::Goodbye),
        Some(Word::No) => Ok(Said::No(String::from_utf8_lossy(content).into_owned())),
        None => Err(LinkError::NotTheOtherEnd),
    }
}

/// What was sealed is a ZeroMQ message too: its parts, and how many there are, are for the other end alone.
fn parts_of(content: &[u8]) -> Result<Vec<Vec<u8>>, LinkError> {
    let mut frames = FrameReader::new(content, content.len());
    let mut parts = Vec::new();
    while let Some(frame) = frames.next_frame()? {
        parts.push(frame.body.to_vec());
    }
    Ok(parts)
}

fn random() -> Result<Random, LinkError> {
    let no_random = || LinkError::Here("the system gives no random bytes".to_owned());
    let mut bytes = [0; KEY_BYTES];
    getrandom::fill(&mut bytes).map_err(|_| no_random())?;
    Random::new(bytes).map_err(|_| no_random())
}

/// An address may be a name, that has several numbers.
fn connect(address: &str) -> Result<TcpStream, LinkError> {
    let unreachable = |error: io::Error| LinkError::Unreachable(format!("{address}: {error}"));
    let numbers = address.to_socket_addrs().map_err(|error| match error.kind() {
        // Calling again would change nothing.
        io::ErrorKind::InvalidInput => LinkError::Here(format!(
            "{address}: give an address and a port, as in 203.0.113.7:7100"
        )),
        _ => unreachable(error),
    })?;
    let mut last_error = io::Error::other("this name leads nowhere");
    for number in numbers {
        match TcpStream::connect_timeout(&number, TIME_TO_COME_IN) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error,
        }
    }
    Err(unreachable(last_error))
}

/// A connection that any thread may cut. A system counts it once: it allows a program 256 of them, or 1,024.
#[derive(Clone)]
struct Connection {
    tcp: Arc<TcpStream>,
    /// Said before it is cut: Windows does not wake a thread that reads.
    is_cut: Arc<AtomicBool>,
}

impl Connection {
    fn new(tcp: TcpStream) -> Self {
        Self { tcp: Arc::new(tcp), is_cut: Arc::default() }
    }

    fn cut(&self) {
        self.is_cut.store(true, Order::Release);
        self.tcp.shutdown(Shutdown::Both).ok(); // it may be closed already
    }
}

/// A connection that is read until a time, and not one byte later: a letter every four seconds keeps nobody.
struct Until {
    connection: Connection,
    reader: TimedReader<Arc<TcpStream>>,
    end: Instant,
}

impl Until {
    fn new(connection: Connection, patience: Duration) -> io::Result<Self> {
        connection.tcp.set_write_timeout(Some(WRITE_PATIENCE))?;
        connection.tcp.set_nodelay(true)?; // a message leaves now, and not with the next one
        let reader = TimedReader::new(Arc::clone(&connection.tcp));
        Ok(Self { connection, reader, end: Instant::now() + patience })
    }
}

impl Read for Until {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        // What is here already is read, even by somebody who comes late.
        let left = self.end.saturating_duration_since(Instant::now());
        let is_cut = || self.connection.is_cut.load(Order::Acquire);
        self.reader.read_unless_left(buffer, left, is_cut)
    }
}

impl Write for Until {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self.connection.tcp).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self.connection.tcp).flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_files::new_key;

    /// A key of its own, last seen at that moment.
    fn key_seen_at(name: &str, time: Option<Instant>) -> KeyFile {
        let path = std::env::temp_dir().join(format!("link-{}-{name}.key", std::process::id()));
        std::fs::remove_file(&path).ok(); // of a run that was killed, under the same number
        let mark = new_key(&path).unwrap().mark();
        KeyFile { path, mark, seen_at: Mutex::new(time) }
    }

    /// An hour ahead, so that a computer as slow as may be is still between two looks.
    #[test]
    fn neutral_between_two_looks_no_message_opens_the_key_file() {
        let in_an_hour = Instant::now().checked_add(Duration::from_secs(3_600));
        let key = key_seen_at("between", in_an_hour);
        std::fs::remove_file(&key.path).unwrap();
        assert!(key.holds_the_same_key());
    }

    /// Each thread of a line asks: the second one must not hear that all is well.
    #[test]
    fn breaking_a_key_that_is_gone_is_gone_for_everyone_who_asks() {
        let key = key_seen_at("gone", None);
        assert!(key.holds_the_same_key());
        thread::sleep(TIME_BETWEEN_LOOKS_AT_A_KEY);
        std::fs::remove_file(&key.path).unwrap();
        assert!(!key.holds_the_same_key());
        assert!(!key.holds_the_same_key());
    }
}
