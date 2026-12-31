//! For the demonstrations and the tests: somebody who holds the cable between two programs. They see each message go by, change it,
//! take it away, send it twice, send their own, or cut the line.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_zmtp::{FrameKind, FrameReader, GREETING_BYTES, write_frame};

use crate::link::{Line, Link, LinkError, MOST_LINES_OF_ONE, Report, new_key_for};
use shares::own_share_of;

#[path = "shares.rs"]
pub mod shares;

const LARGEST_FRAME_BYTES: usize = 1 << 24;
const LONGEST_WAIT: Duration = Duration::from_secs(20);
/// They share the moments of a test: a play leaves connections that end with its program.
const PROGRAMS: usize = 10;
/// In each of them. Most plays wait for a silence.
const PLAYS_AT_ONCE: usize = 4;

/// A folder for one play, with the keys of those who take part. It goes away at the end.
pub struct Stage {
    pub folder: PathBuf,
}

impl Stage {
    pub fn with_keys_of(names: &[&str]) -> Result<Self, Box<dyn Error>> {
        // On a server, everybody writes in this place: under a name that can be guessed, somebody would have put their links there.
        let folder = format!("cookbook-zmtp-{:016x}", getrandom::u64()?);
        let stage = Self { folder: std::env::temp_dir().join(folder) };
        fs::create_dir_all(&stage.folder)?;
        for name in names {
            new_key_for(&stage.keys().to_string_lossy(), name)?;
        }
        Ok(stage)
    }

    pub fn keys(&self) -> PathBuf {
        self.folder.join("keys")
    }

    pub fn key_of(&self, name: &str) -> PathBuf {
        self.keys().join(format!("{name}.key"))
    }

    /// Another key, in a file of the same name.
    pub fn false_key_of(&self, name: &str) -> Result<PathBuf, Box<dyn Error>> {
        let folder = self.file("false-keys");
        new_key_for(&folder.to_string_lossy(), name)?;
        Ok(folder.join(format!("{name}.key")))
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder); // the system empties this place too
    }
}

/// Somebody who opens one line more than a key may have. `greet` says what each of them begins with. How long the last one took to come in: its place is
/// that of the oldest one, that has to end first.
pub fn one_line_too_many(
    line: &Line,
    address: &str,
    key_file: &Path,
    greet: impl Fn(&Link) -> Result<(), LinkError>,
) -> Result<Duration, LinkError> {
    let mut held = Vec::new();
    for _ in 0..MOST_LINES_OF_ONE {
        let link = line.call(address, key_file)?;
        greet(&link)?;
        held.push(link);
    }
    let started = Instant::now();
    line.call(address, key_file)?;
    Ok(started.elapsed())
}

/// What a program reports, one line after the other.
pub struct Reports(Receiver<String>);

impl Reports {
    pub fn new() -> (Report, Self) {
        let (sender, receiver) = channel();
        let sender = Mutex::new(sender);
        let report: Report = Arc::new(move |line| {
            let _ = lock(&sender).send(line); // the play may be over
        });
        (report, Self(receiver))
    }

    /// The line that has these words, if it was reported already.
    pub fn already_with(&self, words: &str) -> Option<String> {
        self.0.try_iter().find(|line| line.contains(words))
    }

    /// The next line that has these words, from there on.
    pub fn next_with(&self, words: &str) -> Result<String, Box<dyn Error>> {
        loop {
            let line = self.0.recv_timeout(LONGEST_WAIT);
            let line = line.map_err(|_| format!("nobody reported {words:?}"))?;
            if let Some(place) = line.find(words) {
                return Ok(line[place..].to_owned());
            }
        }
    }
}

/// Who a message is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    Server,
    Caller,
}

/// What somebody who holds the cable can do with a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trick {
    Change,
    SendTwice,
    TakeAway,
    /// It leaves after the one that follows it.
    HoldBack,
    /// One of their own goes first, with the number of the true one.
    SlipOneIn,
    /// Back to who said it, in the place of what they are waiting for.
    SendBack,
    CutBefore,
    CutAfter,
    /// This one and all those that follow, and the connection stays open.
    KeepAll,
}

impl Trick {
    pub const ALL: [Self; 9] = [
        Self::Change,
        Self::SendTwice,
        Self::TakeAway,
        Self::HoldBack,
        Self::SlipOneIn,
        Self::SendBack,
        Self::CutBefore,
        Self::CutAfter,
        Self::KeepAll,
    ];
}

/// Plays a story again and again, with each trick on the first message that goes by, on the second one, and so on: the worst moment is
/// among them.
pub fn at_each_moment(messages: usize, story: impl Fn(Moment) + Sync) {
    let Some(share) = own_share_of(PROGRAMS) else {
        return;
    };
    let moments: Vec<Moment> = Trick::ALL
        .into_iter()
        .flat_map(|trick| (0..messages).map(move |message| Moment { trick, message }))
        .skip(share)
        .step_by(PROGRAMS)
        .collect();
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..PLAYS_AT_ONCE {
            scope.spawn(|| {
                while let Some(moment) = moments.get(next.fetch_add(1, Ordering::Relaxed)) {
                    story(*moment);
                }
            });
        }
    });
}

/// One trick, on the message that has this number among all those that go by, in both directions.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    pub trick: Trick,
    pub message: usize,
}

/// Who holds the cable.
pub struct Intruder {
    /// Where the callers believe that the server is.
    pub address: String,
    wire: Arc<Wire>,
}

struct Wire {
    server: SocketAddr,
    /// How long each message for the caller is kept back, one after the other.
    keeps_back: Duration,
    /// Each frame that went by, both ways.
    seen: Mutex<Vec<Vec<u8>>>,
    plans: Mutex<Plans>,
    /// The way to the server, on the last connection.
    way: Mutex<Option<TcpStream>>,
}

#[derive(Default)]
struct Plans {
    /// Each for the next message that somebody reads.
    next: Vec<(Reader, Trick)>,
    moment: Option<Moment>,
    messages: usize,
}

type Frame = (FrameKind, Vec<u8>);

impl Intruder {
    pub fn in_front_of(server: SocketAddr) -> io::Result<Self> {
        Self::who_keeps_back(server, Duration::ZERO)
    }

    /// Nothing is changed and nothing is missing. When the server says more messages than pass by in the same time, they come later and
    /// later.
    pub fn who_keeps_back(server: SocketAddr, each_message: Duration) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let wire = Wire {
            server,
            keeps_back: each_message,
            seen: Mutex::default(),
            plans: Mutex::default(),
            way: Mutex::default(),
        };
        let intruder = Self { address: listener.local_addr()?.to_string(), wire: Arc::new(wire) };
        let wire = Arc::clone(&intruder.wire);
        thread::spawn(move || {
            for caller in listener.incoming().flatten() {
                wire.stand_between(&caller).ok(); // the one who called sees that nobody is there
            }
        });
        Ok(intruder)
    }

    pub fn who_waits_for(server: SocketAddr, moment: Moment) -> io::Result<Self> {
        let intruder = Self::in_front_of(server)?;
        lock(&intruder.wire.plans).moment = Some(moment);
        Ok(intruder)
    }

    /// Whether these words went by, for anybody to read.
    pub fn has_read(&self, words: &str) -> bool {
        let words = words.as_bytes();
        lock(&self.wire.seen).iter().any(|seen| seen.windows(words.len()).any(|part| part == words))
    }

    /// All that went by, both ways.
    pub fn seen(&self) -> Vec<Vec<u8>> {
        lock(&self.wire.seen).clone()
    }

    /// On the next message that this one reads, once the caller is let in.
    pub fn play(&self, trick: Trick, reader: Reader) {
        lock(&self.wire.plans).next.push((reader, trick));
    }

    pub fn send_bytes(&self, bytes: &[u8]) -> io::Result<()> {
        let mut way = lock(&self.wire.way);
        way.as_mut().ok_or(io::ErrorKind::NotConnected)?.write_all(bytes)
    }

    /// Four tricks, each on a message that somebody says when `speak` tells them to. Each time the link ends, the one who reads it reports
    /// why, and the caller calls again. Then a call with a false key.
    pub fn tries(
        &self,
        play: &Play<'_>,
        mut speak: impl FnMut() -> Result<(), Box<dyn Error>>,
    ) -> Result<Vec<String>, Box<dyn Error>> {
        let mut told = Vec::new();
        for (trick, what) in [
            (Trick::Change, "change a message"),
            (Trick::SendTwice, "send one twice"),
            (Trick::TakeAway, "take one away"),
            (Trick::SlipOneIn, "send one of their own"),
        ] {
            self.play(trick, play.reader);
            speak()?;
            let reported = play.reports.next_with(play.reported)?;
            let reason = reported.trim_start_matches(play.reported);
            told.push(format!("they {what}: the line ends, {reason}"));
        }
        let _refused = play.line.call(&self.address, &play.stage.false_key_of(play.caller)?);
        let not_let_in = play.reports.next_with("not let in, ")?;
        told.push(format!("they call with a key of their own: {not_let_in}"));
        Ok(told)
    }
}

/// Those that the intruder listens to.
pub struct Play<'play> {
    pub stage: &'play Stage,
    pub line: &'play Line,
    pub reports: &'play Reports,
    /// Who reads the messages that they touch, and the words that come before the reason why the line ends.
    pub reader: Reader,
    pub reported: &'play str,
    /// The name of the one who calls through the intruder.
    pub caller: &'play str,
}

impl Wire {
    fn stand_between(self: &Arc<Self>, caller: &TcpStream) -> io::Result<()> {
        let server = TcpStream::connect(self.server)?;
        *lock(&self.way) = Some(server.try_clone()?);
        for (from, to, reader) in
            [(caller, &server, Reader::Server), (&server, caller, Reader::Caller)]
        {
            let (from, to, wire) = (from.try_clone()?, to.try_clone()?, Arc::clone(self));
            thread::spawn(move || {
                wire.carry(&from, &to, reader).ok();
                for end in [from, to] {
                    end.shutdown(Shutdown::Both).ok(); // one side left: so does the other
                }
            });
        }
        Ok(())
    }

    fn carry(
        &self,
        mut from: &TcpStream,
        mut to: &TcpStream,
        reader: Reader,
    ) -> Result<(), Box<dyn Error>> {
        let mut greeting = [0; GREETING_BYTES];
        from.read_exact(&mut greeting)?;
        to.write_all(&greeting)?;
        let mut frames = FrameReader::new(from, LARGEST_FRAME_BYTES);
        let mut held_back: Option<Frame> = None;
        let (mut said, mut is_touched) = (0, false);
        while let Some(frame) = frames.next_frame()? {
            let frame = (frame.kind, frame.body.to_vec());
            lock(&self.seen).push(frame.1.clone());
            said += u32::from(frame.0 != FrameKind::Command);
            // Once they touched it, this line is over: the next trick is for the next call.
            let trick = if is_touched { None } else { self.trick_for(&frame, reader, said) };
            is_touched |= trick.is_some();
            if trick == Some(Trick::HoldBack) {
                held_back = Some(frame);
                continue;
            }
            let mut leaving = match trick {
                None | Some(Trick::CutAfter) => vec![frame],
                Some(Trick::Change) => vec![changed(frame)],
                Some(Trick::SendTwice) => vec![frame.clone(), frame],
                Some(Trick::SlipOneIn) => vec![one_of_their_own(&frame)?, frame],
                Some(Trick::TakeAway | Trick::HoldBack) => Vec::new(),
                Some(Trick::SendBack) => {
                    frames.stream_mut().write_all(&bytes_of(&[frame]))?;
                    Vec::new()
                }
                Some(Trick::CutBefore) => return Ok(()),
                Some(Trick::KeepAll) => {
                    while frames.next_frame()?.is_some() {}
                    return Ok(());
                }
            };
            leaving.extend(held_back.take());
            if reader == Reader::Caller {
                thread::sleep(self.keeps_back);
            }
            to.write_all(&bytes_of(&leaving))?;
            if trick == Some(Trick::CutAfter) {
                return Ok(());
            }
        }
        Ok(())
    }

    /// The commands of ZeroMQ go by as they are. `said` counts the messages that this one read since the call.
    fn trick_for(&self, frame: &Frame, reader: Reader, said: u32) -> Option<Trick> {
        if frame.0 == FrameKind::Command {
            return None;
        }
        let mut plans = lock(&self.plans);
        let number = plans.messages;
        plans.messages += 1;
        let at_the_door = match reader {
            Reader::Server => 3, // a name, a call, a sign of life
            Reader::Caller => 2,
        };
        let is_next = |(wanted, _): &(Reader, Trick)| *wanted == reader && said > at_the_door;
        if let Some(place) = plans.next.iter().position(is_next) {
            return Some(plans.next.remove(place).1);
        }
        plans.moment.filter(|moment| moment.message == number).map(|moment| moment.trick)
    }
}

fn changed((kind, mut body): Frame) -> Frame {
    if let Some(byte) = body.last_mut() {
        *byte ^= 1;
    }
    (kind, body)
}

/// With the number of a true one, and a seal made without the key.
fn one_of_their_own((kind, body): &Frame) -> Result<Frame, getrandom::Error> {
    let mut body = body.clone();
    if let Some((_number, rest)) = body.split_first_chunk_mut::<4>() {
        getrandom::fill(rest)?;
    }
    Ok((*kind, body))
}

fn bytes_of(frames: &[Frame]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (kind, body) in frames {
        write_frame(&mut bytes, *kind, body);
    }
    bytes
}

/// Whatever another thread did, what they saw stays there.
fn lock<Shared>(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
