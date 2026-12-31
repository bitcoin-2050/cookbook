//! Tells whoever listens what just happened, as a ZeroMQ publisher does: from any language, a `SUB` socket hears it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bitcoin2050_timed_stream::TimedReader;
use bitcoin2050_zmtp::{
    FrameReader, Ping, ReadFrameError, SocketType, Subscription, encode_message, shake_hands_as,
};

/// The largest message. A listener that allows less would hang up on a larger one.
pub const LARGEST_MESSAGE_BYTES: usize = 64 * 1024;
/// The start of a topic is far below.
const LARGEST_REQUEST_BYTES: usize = 1024;
/// For somebody who calls and says nothing.
const HANDSHAKE_PATIENCE: Duration = Duration::from_secs(5);
/// Somebody who has read nothing for so long is let go.
const WRITE_PATIENCE: Duration = Duration::from_secs(10);
/// What waits for a slow listener. Beyond, it loses messages, and the number of the next one shows it.
const MOST_WAITING_MESSAGES: usize = 1_000;
/// The first message that a listener has of a topic goes beyond, up to this: without its number, nobody could count those that come next.
const MOST_WAITING_WITH_FIRST_ONES: usize = 2 * MOST_WAITING_MESSAGES;
const PAUSE_AFTER_A_FAILED_CALL: Duration = Duration::from_millis(100);

#[derive(Clone)]
pub struct Publisher(Arc<Mutex<News>>);

impl Publisher {
    /// Lets the listeners in from now on, a thread for each.
    pub fn open(listener: TcpListener) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self::open_as(listener, now.as_nanos().to_string().as_bytes())
    }

    /// The same for one that says what another publisher says: `start` is a start of that one, or nothing when nobody knows it.
    pub fn open_as(listener: TcpListener, start: &[u8]) -> Self {
        let publisher = Self(Arc::new(Mutex::new(News { start: start.into(), ..News::default() })));
        let door = publisher.clone();
        thread::spawn(move || {
            loop {
                let Ok((stream, _address)) = listener.accept() else {
                    thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
                    continue;
                };
                let publisher = door.clone();
                // An error is a listener who left, and nobody waits for them.
                thread::spawn(move || publisher.welcome(&Arc::new(stream)).map_err(|_| ()));
            }
        });
        publisher
    }

    /// Gives a message to those who listen to this topic, and says how many they are. It waits for nobody.
    pub fn publish(&self, topic: &str, message: &[u8]) -> Result<usize, TooLong> {
        let bytes = message.len().max(topic.len());
        if bytes > LARGEST_MESSAGE_BYTES {
            return Err(TooLong(bytes));
        }
        let mut news = self.lock();
        let counter = news.counters.entry(topic.to_owned()).or_default();
        let number = counter.to_le_bytes();
        *counter = counter.wrapping_add(1);
        Ok(news.tell(&[topic.as_bytes(), message, &number]))
    }

    /// For the messages of another publisher: they go on as they are, with its numbers. Whoever counts them sees all that was lost, wherever
    /// it was.
    pub fn pass_on(&self, parts: &[&[u8]]) -> Result<usize, TooLong> {
        let longest = parts.iter().map(|part| part.len()).max().unwrap_or_default();
        if longest > LARGEST_MESSAGE_BYTES {
            return Err(TooLong(longest));
        }
        Ok(self.lock().tell(parts))
    }

    /// Those who come from now on are told that this is that start.
    pub fn set_start(&self, start: &[u8]) {
        self.lock().start = start.into();
    }

    /// Before the program ends: what waits still leaves.
    pub fn finish(self) {
        self.hang_up();
    }

    /// Everybody is hung up on, once they have what waits for them. They call again.
    pub fn hang_up(&self) {
        let listeners: Vec<Listener> =
            self.lock().listeners.drain().map(|(_, listener)| listener).collect();
        for Listener { queue, writer, .. } in listeners {
            drop(queue);
            let _ = writer.join(); // one that failed is a listener who left
        }
    }

    /// How many threads wait for what a listener asks.
    #[cfg(test)]
    pub fn listening_threads(&self) -> usize {
        const OTHERS: usize = 2; // the one at the door, and whoever asks
        Arc::strong_count(&self.0) - OTHERS
    }

    /// One listener, until it leaves.
    fn welcome(&self, connection: &Arc<TcpStream>) -> Result<(), ReadFrameError> {
        let mut stream = &**connection;
        stream.set_read_timeout(Some(HANDSHAKE_PATIENCE))?;
        stream.set_write_timeout(Some(WRITE_PATIENCE))?;
        stream.set_nodelay(true)?; // a message leaves now, and not with the next one
        // The start goes where a ZeroMQ socket says its name: `Counters` looks at it, and other listeners do not.
        let start = Arc::clone(&self.lock().start);
        shake_hands_as(&mut stream, SocketType::Pub, &start)?;

        let (queue, messages) = sync_channel(MOST_WAITING_WITH_FIRST_ONES);
        let waiting = Arc::new(AtomicUsize::new(0));
        let (own_connection, left) = (Arc::clone(connection), Arc::clone(&waiting));
        let is_over = Arc::new(AtomicBool::new(false));
        let ends = Arc::clone(&is_over);
        let writer = thread::spawn(move || {
            let written = write_all(&own_connection, &messages, &left);
            ends.store(true, Ordering::Release); // first: Windows does not wake the thread that reads
            let _ = own_connection.shutdown(Shutdown::Both);
            written
        });
        let number = {
            let mut news = self.lock();
            news.next_listener += 1;
            let number = news.next_listener;
            let listener =
                Listener { prefixes: Vec::new(), topics: HashSet::new(), queue, waiting, writer };
            news.listeners.insert(number, listener);
            number
        };
        let reader = TimedReader::new(stream);
        let ended = self.take_requests(number, Asked { reader, is_over: &is_over });
        self.lock().listeners.remove(&number);
        ended
    }

    fn take_requests(&self, number: u64, asked: Asked<'_>) -> Result<(), ReadFrameError> {
        let mut requests = FrameReader::new(asked, LARGEST_REQUEST_BYTES);
        while let Some(frame) = requests.next_frame()? {
            let mut news = self.lock();
            let Some(listener) = news.listeners.get_mut(&number) else {
                return Ok(());
            };
            if let Some(ping) = Ping::parse(frame.kind, frame.body)? {
                // It asks whether we are there. A full queue answers well enough.
                if listener.give(&ping.pong().into(), MOST_WAITING_MESSAGES) == Given::HasLeft {
                    return Ok(());
                }
                continue;
            }
            match Subscription::parse(frame.kind, frame.body)? {
                Some(Subscription::Subscribe(start)) => listener.prefixes.push(start),
                Some(Subscription::Cancel(start)) => {
                    listener.prefixes.retain(|kept| *kept != start);
                }
                None => {}
            }
        }
        Ok(())
    }

    /// A thread that stopped left the list whole: each change to it is one line.
    fn lock(&self) -> MutexGuard<'_, News> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// It did not leave: those who listen would hang up on it.
#[derive(Debug, PartialEq, Eq)]
pub struct TooLong(usize);

impl fmt::Display for TooLong {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} bytes, and a message has {LARGEST_MESSAGE_BYTES} at most", self.0)
    }
}

impl std::error::Error for TooLong {}

struct Listener {
    /// How the topics that it wants start.
    prefixes: Vec<Vec<u8>>,
    /// Those that it had a message of.
    topics: HashSet<Vec<u8>>,
    queue: SyncSender<Arc<[u8]>>,
    /// How many messages are in its queue.
    waiting: Arc<AtomicUsize>,
    writer: JoinHandle<io::Result<()>>,
}

/// What became of a message for one listener.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Given {
    IsWaiting,
    IsLost,
    HasLeft,
}

impl Listener {
    fn wants(&self, topic: &[u8]) -> bool {
        self.prefixes.iter().any(|start| topic.starts_with(start))
    }

    /// The first message of a topic is given even when the queue is full. When there is no place for that one either, the listener is let
    /// go: it sees the line end, and calls again.
    fn hears(&mut self, topic: &[u8], message: &Arc<[u8]>) -> Given {
        if self.topics.contains(topic) {
            return self.give(message, MOST_WAITING_MESSAGES);
        }
        match self.give(message, MOST_WAITING_WITH_FIRST_ONES) {
            Given::IsWaiting => {
                self.topics.insert(topic.to_vec());
                Given::IsWaiting
            }
            Given::IsLost | Given::HasLeft => Given::HasLeft,
        }
    }

    /// Unless `most` messages wait already.
    fn give(&self, message: &Arc<[u8]>, most: usize) -> Given {
        if self.waiting.load(Ordering::Relaxed) >= most {
            return Given::IsLost;
        }
        self.waiting.fetch_add(1, Ordering::Relaxed); // before it can leave
        match self.queue.try_send(Arc::clone(message)) {
            Ok(()) => Given::IsWaiting,
            Err(TrySendError::Full(_)) => {
                self.waiting.fetch_sub(1, Ordering::Relaxed);
                Given::IsLost
            }
            Err(TrySendError::Disconnected(_)) => Given::HasLeft,
        }
    }
}

#[derive(Default)]
struct News {
    /// Which start of the publisher this is. The numbers begin at 0 with each, and somebody who calls again must know it.
    start: Arc<[u8]>,
    listeners: HashMap<u64, Listener>,
    next_listener: u64,
    /// How many messages each topic had.
    counters: HashMap<String, u32>,
}

impl News {
    /// Puts a message in the queue of those who want it, and says how many they are.
    fn tell(&mut self, parts: &[&[u8]]) -> usize {
        let topic = parts.first().copied().unwrap_or_default();
        let encoded: Arc<[u8]> = encode_message(parts).into();
        let mut count = 0;
        self.listeners.retain(|_, listener| {
            if !listener.wants(topic) {
                return true;
            }
            let given = listener.hears(topic, &encoded);
            count += usize::from(given == Given::IsWaiting);
            given != Given::HasLeft
        });
        count
    }
}

/// What a listener asks, which may be nothing for days, until nobody writes to it any more.
struct Asked<'listener> {
    reader: TimedReader<&'listener TcpStream>,
    is_over: &'listener AtomicBool,
}

impl Read for Asked<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let is_over = || self.is_over.load(Ordering::Acquire);
        self.reader.read_unless_left(buffer, Duration::MAX, is_over)
    }
}

/// The only one who writes to a listener, so that a slow one holds nobody.
fn write_all(
    mut listener: &TcpStream,
    messages: &Receiver<Arc<[u8]>>,
    waiting: &AtomicUsize,
) -> io::Result<()> {
    messages.iter().try_for_each(|message| {
        waiting.fetch_sub(1, Ordering::Relaxed);
        listener.write_all(&message)
    })
}
