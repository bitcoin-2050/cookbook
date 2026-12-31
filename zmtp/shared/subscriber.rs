//! Listens to a ZeroMQ publisher for as long as it speaks, whatever its language: a program of yours, or a Bitcoin node.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{HashMap, HashSet};
use std::io::{self, ErrorKind, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use bitcoin2050_timed_stream::TimedTcpStream;
use bitcoin2050_zmtp::{FrameReader, Ping, ReadFrameError, SocketType, Subscription, shake_hands};

/// What listens on a wrong port may never answer.
const HANDSHAKE_PATIENCE: Duration = Duration::from_secs(5);
/// After a silence as long as this, the publisher is asked whether it is there; after another, it is gone.
pub const LONGEST_SILENCE: Duration = Duration::from_secs(30);

pub struct Subscriber {
    reader: FrameReader<TimedTcpStream>,
    /// Which start of the publisher this is, when it says it. Ours do, other programs do not.
    pub start: Vec<u8>,
}

/// What a publisher says, in its parts: a topic, what happened, and often a number that counts the messages of this topic. Some say all
/// of it in one part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message(pub Vec<Vec<u8>>);

impl Message {
    pub fn topic(&self) -> String {
        String::from_utf8_lossy(self.part(0)).into_owned()
    }

    pub fn body(&self) -> &[u8] {
        self.part(1)
    }

    pub fn number(&self) -> Option<u32> {
        self.part(2).try_into().ok().map(u32::from_le_bytes)
    }

    /// `orders: two lamps`
    pub fn text(&self) -> String {
        let texts = self.0.iter().take(2).map(|part| String::from_utf8_lossy(part));
        texts.collect::<Vec<_>>().join(": ")
    }

    fn part(&self, place: usize) -> &[u8] {
        self.0.get(place).map(Vec::as_slice).unwrap_or_default()
    }
}

/// Which number comes next, for each topic. Keep it from one call to the next: what was said while nobody listened is counted too.
#[derive(Debug, Default)]
pub struct Counters {
    next: HashMap<String, u32>,
    /// What the publisher said of its start at the last call. `None` before one came through.
    start: Option<Vec<u8>>,
    /// We called, and nobody was there.
    was_away: bool,
    /// This start began after we had heard another one. It counts from 0, so its first message may not be the first that we hear.
    began_after_us: bool,
    /// We heard this start before, and call it again: a topic may have begun in between.
    came_back: bool,
    /// When nothing says whether the publisher was started since our last call: the topics heard since then.
    in_doubt: Option<HashSet<String>>,
}

/// How many messages of a topic were lost just before one of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Lost {
    pub count: u32,
    /// How many it is if the publisher was started while we did not listen, when nobody can tell.
    pub if_started: Option<u32>,
    /// How many it is if the topic began while we did not listen, when nobody can tell. It may be older than our first call.
    pub if_new: Option<u32>,
}

impl Lost {
    /// `3 messages were lost`, or `1 message was lost`, for `what` they are and what became of them. Nothing when there is nothing to say.
    pub fn in_words(self, what: &str, became: &str) -> Option<String> {
        let told = |count: u32| match count {
            1 => format!("1 {what} was {became}"),
            _ => format!("{count} {what}s were {became}"),
        };
        match self {
            Self { if_new: Some(others), .. } => {
                Some(format!("{} if this topic began meanwhile", told(others)))
            }
            Self { count: 0, if_started: None, .. } => None,
            Self { count, if_started: None, .. } => Some(told(count)),
            Self { count: 0, if_started: Some(others), .. } => {
                Some(format!("{} if it was started meanwhile", told(others)))
            }
            Self { count, if_started: Some(others), .. } => {
                Some(format!("{}, or {others} if it was started meanwhile", told(count)))
            }
        }
    }
}

impl Counters {
    /// Calls the publisher, and looks whether it was started again since the last call: it counts from 0 then.
    pub fn call(
        &mut self,
        address: &str,
        topics: &[&str],
        largest_bytes: usize,
    ) -> io::Result<Subscriber> {
        let called = Subscriber::call(address, topics, largest_bytes, LONGEST_SILENCE);
        match &called {
            Ok(subscriber) => self.it_answers(&subscriber.start),
            Err(error) => self.was_away |= error.kind() == ErrorKind::ConnectionRefused,
        }
        called
    }

    /// `start` is what the publisher says of its start. Without it, or before we heard one, nobody knows whether this is another start.
    pub fn it_answers(&mut self, start: &[u8]) {
        let was_away = std::mem::take(&mut self.was_away);
        self.came_back = false;
        let is_in_doubt = match self.start.replace(start.to_vec()) {
            None => was_away,
            Some(known) if known.is_empty() || start.is_empty() => true,
            Some(known) => {
                if known == start {
                    self.came_back = true;
                } else {
                    self.next.clear();
                    self.began_after_us = true;
                }
                false
            }
        };
        self.in_doubt = is_in_doubt.then(HashSet::new);
    }

    /// How many messages of this topic were lost just before this one.
    pub fn lost_before(&mut self, message: &Message) -> Lost {
        let Some(number) = message.number() else { return Lost::default() };
        let topic = message.topic();
        let is_in_doubt =
            self.in_doubt.as_mut().is_some_and(|heard_since| heard_since.insert(topic.clone()));
        let expected = self.next.insert(topic, number.wrapping_add(1));
        let may_be_new = expected.is_none() && self.came_back && !self.began_after_us;
        // The first that we hear: we were not there before, or the publisher was not.
        let expected = expected.or(self.began_after_us.then_some(0)).unwrap_or(number);
        let ahead = number.wrapping_sub(expected);
        // Half of all numbers are ahead, and the others behind (RFC 1982): those come from a publisher that was started again.
        if ahead >= 1 << 31 {
            return Lost { count: number, ..Lost::default() };
        }
        let if_started = (is_in_doubt && number > ahead).then_some(number);
        let if_new = (may_be_new && number > 0).then_some(number);
        Lost { count: ahead, if_started, if_new }
    }
}

impl Subscriber {
    /// Listens to the topics that start so. An empty text listens to everything.
    pub fn call(
        address: &str,
        topics: &[&str],
        largest_bytes: usize,
        longest_silence: Duration,
    ) -> io::Result<Self> {
        let mut stream = TimedTcpStream::new(connect(address)?);
        stream.set_read_timeout(Some(HANDSHAKE_PATIENCE))?;
        stream.set_write_timeout(Some(HANDSHAKE_PATIENCE));
        let publisher = shake_hands(&mut stream, SocketType::Sub).map_err(in_words)?;
        for topic in topics {
            let subscription = Subscription::Subscribe((*topic).into());
            stream.write_all(&subscription.encode(publisher.version))?;
        }
        stream.set_read_timeout(Some(longest_silence))?;
        Ok(Self { reader: FrameReader::new(stream, largest_bytes), start: publisher.identity })
    }

    /// The next message, however long it takes; `None` when the publisher has stopped. One that is frozen hangs up no more than one that
    /// has no news. So a silence is a question, and the next one an error, when not a byte came in between.
    pub fn next_message(&mut self) -> io::Result<Option<Message>> {
        let mut heard_before_asking = None;
        loop {
            match self.reader.next_message_answering_pings() {
                Err(ReadFrameError::Stream(error))
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    if heard_before_asking == Some(self.reader.received_bytes()) {
                        return Err(io::Error::other("it no longer answers"));
                    }
                    heard_before_asking = Some(self.reader.received_bytes());
                    self.reader.send(&Ping::new().encode())?;
                }
                Ok(parts) => return Ok(parts.map(Message)),
                Err(error) => return Err(in_words(error)),
            }
        }
    }
}

/// The reason alone: that it was found while a frame was read helps nobody.
fn in_words(error: ReadFrameError) -> io::Error {
    match error {
        ReadFrameError::Stream(error) => error,
        ReadFrameError::Refused(refusal) => io::Error::other(refusal),
    }
}

fn connect(address: &str) -> io::Result<TcpStream> {
    let mut last_error = io::Error::other("this name leads nowhere");
    for number in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&number, HANDSHAKE_PATIENCE) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}
