//! Carries what a ZeroMQ publisher says from one machine to another. At both ends any ZeroMQ program can speak and listen, and
//! between the two nobody else does. When the line is cut, what is said meanwhile waits on the side of the publisher.

#![allow(dead_code, reason = "each side takes a part of it")]

use std::error::Error;
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::again::for_ever;
use crate::link::{Line, Link, LinkError, Report, Speaker};
use crate::publisher::{LARGEST_MESSAGE_BYTES, Publisher};
use crate::recent::{Place, Recent, number_in};
use crate::subscriber::{self, Message, Subscriber};

/// A topic, a message, and their numbers.
const LARGEST_CARRIED_BYTES: usize = 2 * LARGEST_MESSAGE_BYTES + 1024;
/// A larger one is read, and left out. Above this, the publisher is hung up on.
const LARGEST_READ_BYTES: usize = 16 << 20;
const LONGEST_SILENCE: Duration = Duration::from_secs(15);
const LONGEST_DELAY: Duration = Duration::from_secs(60);
/// What waits for the machines whose line is cut. The oldest go first.
const KEPT_BYTES: usize = 64 << 20;
/// Those who listen at the other end were hung up on, and call again: our programs after a second, and ZeroMQ sooner.
const TIME_TO_CALL_AGAIN: Duration = Duration::from_secs(3);
/// How long a thread that has nothing to say waits before it looks whether the other machine is still there.
const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);

pub fn line(report: Report) -> Line {
    let (largest_bytes, longest_silence) = (LARGEST_CARRIED_BYTES, LONGEST_SILENCE);
    let longest_delay = LONGEST_DELAY;
    Line { purpose: "carry-news 2", largest_bytes, longest_silence, longest_delay, report }
}

/// What the publisher says, and which start of it says it now: its numbers begin at 0 with each.
struct News {
    recent: Recent<Arc<(Source, Message)>>,
    now: Mutex<Source>,
}

/// The start that a publisher says of itself. One that says nothing may have been started again each time that we call it: a zero, then when
/// that was. ZeroMQ has no name that begins with a zero.
type Source = Vec<u8>;

/// Beside the publisher: gives its messages to the machines whose key is in the folder, for ever.
pub fn give(
    line: &Line,
    listener: &TcpListener,
    keys: &Path,
    publisher: &str,
) -> Result<(), Box<dyn Error>> {
    let news = Arc::new(News { recent: Recent::new(KEPT_BYTES)?, now: Mutex::default() });
    let (kept, own_line, publisher) = (Arc::clone(&news), line.clone(), publisher.to_owned());
    thread::spawn(move || {
        let report = |reason| (own_line.report)(reason);
        for_ever(&publisher, report, || listen(&publisher, &own_line, &kept))
    });
    line.serve(listener, keys, move |_name, machine| give_to_one(machine, &news))
}

/// Keeps what the publisher says, until it stops.
fn listen(publisher: &str, line: &Line, news: &News) -> Result<(), Box<dyn Error>> {
    let mut heard =
        Subscriber::call(publisher, &[""], LARGEST_READ_BYTES, subscriber::LONGEST_SILENCE)?;
    let mut source = std::mem::take(&mut heard.start);
    if source.is_empty() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        source = format!("\0{}", now.as_nanos()).into();
    }
    news.now.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&source);
    while let Some(message) = heard.next_message()? {
        let bytes = message.0.iter().map(Vec::len).sum();
        let is_short = message.0.iter().all(|part| part.len() <= LARGEST_MESSAGE_BYTES);
        if is_short && line.check(&carried(&[0; 8], &source, &message)).is_ok() {
            news.recent.add(Arc::new((source.clone(), message)), bytes);
        } else {
            // It is left out, and the others go on. Whoever counts them sees that one is missing.
            let topic = message.topic();
            (line.report)(format!("{topic}: a message of {bytes} bytes is too long to be carried"));
        }
    }
    Ok(())
}

fn give_to_one(machine: &mut Link, news: &Arc<News>) -> Result<(), Box<dyn Error>> {
    let wanted = machine.hear()?.unwrap_or_default();
    let [topic, start, next] = wanted.as_slice() else {
        return Err("it did not say which topics it wants".into());
    };
    let (topic, known) = (topic.clone(), Place::read(start, next)?);
    let news = Arc::clone(news);
    // Each machine has a thread that speaks to it: a slow one holds nobody.
    machine.speaker().speak(move |machine| tell(machine, &news, &topic, &known))?;
    while machine.hear()?.is_some() {}
    Ok(())
}

/// Goes on from where the machine is, and stays.
fn tell(machine: &Speaker, news: &News, topic: &[u8], known: &Place) -> Result<(), LinkError> {
    let place = news.recent.place_after(known);
    let source = news.now.lock().unwrap_or_else(PoisonError::into_inner).clone();
    machine.say(&[&place.start, &place.next.to_le_bytes(), &source])?;
    let mut next = place.next;
    loop {
        let Some((number, said)) = news.recent.next(next, TIME_BETWEEN_LOOKS) else {
            machine.still_here()?;
            continue;
        };
        next = number + 1;
        let (source, message) = &*said;
        if message.0.first().is_some_and(|own_topic| own_topic.starts_with(topic)) {
            machine.say(&carried(&next.to_le_bytes(), source, message))?;
        }
    }
}

/// Where the other machine is once it has this message, who said it, then the message as it is.
fn carried<'parts>(
    next: &'parts [u8],
    source: &'parts [u8],
    message: &'parts Message,
) -> Vec<&'parts [u8]> {
    [next, source].into_iter().chain(message.0.iter().map(Vec::as_slice)).collect()
}

/// Where the other machine is. Kept from one call to the next: nothing is missing then, and nothing comes twice.
#[derive(Default)]
pub struct Followed {
    place: Place,
    source: Source,
}

impl Followed {
    /// The numbers of the messages begin again with each start of their publisher. So `ours` does what it did: it hangs up on those who listen
    /// here, and they count from 0 when they call again. What is said meanwhile waits at the other end.
    fn is_said_by(&mut self, source: &[u8], ours: &Publisher) {
        if self.source == source {
            return;
        }
        ours.set_start(if source.starts_with(&[0]) { &[] } else { source });
        if !self.source.is_empty() {
            ours.hang_up();
            thread::sleep(TIME_TO_CALL_AGAIN);
        }
        self.source = source.to_vec();
    }
}

/// On the other machine: asks for the topics that start so, and gives them to `publisher`, until the line ends. Keep `followed` from one call
/// to the next.
pub fn take(
    line: &Line,
    address: &str,
    key_file: &Path,
    topic: &str,
    followed: &mut Followed,
    publisher: &Publisher,
) -> Result<(), Box<dyn Error>> {
    let mut giver = line.call(address, key_file)?;
    let known = &followed.place;
    giver.say(&[topic.as_bytes(), &known.start, &known.next.to_le_bytes()])?;
    let first = giver.hear()?.ok_or(LinkError::HungUp)?;
    let [start, next, source] = first.as_slice() else {
        return Err(LinkError::NotTheOtherEnd.into());
    };
    followed.place = Place::read(start, next)?;
    if followed.source.is_empty() {
        followed.is_said_by(source, publisher); // later, what waits from the source before comes first
    }
    while let Some(carried) = giver.hear()? {
        let [next, source, parts @ ..] = carried.as_slice() else {
            return Err(LinkError::NotTheOtherEnd.into());
        };
        followed.is_said_by(source, publisher);
        let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        if let Err(error) = publisher.pass_on(&parts) {
            (line.report)(format!("left out: {error}")); // the other end allows more than we do
        }
        followed.place.next = number_in(next)?;
    }
    Ok(())
}
