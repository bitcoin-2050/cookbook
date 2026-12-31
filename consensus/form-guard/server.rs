//! The small web server of the form: its page, its questions, and the messages that come with their work.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::VecDeque;
use std::error::Error;
use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bitcoin2050_consensus::U256;
use bitcoin2050_primitives::hex;
use bitcoin2050_timed_stream::TimedReader;

use crate::guard::{Guard, Question, Refusal, stamped};
use crate::http_message::{Message, NotRead, Until, let_them_read};

const PAGE: &str = include_str!("page.html");
/// On each answer of this program. An answer without it comes from something in front of it, Nginx for example, that has only an error of its
/// own to show: the page then says a sentence, and not that error.
pub const OUR_HEADER: &str = "X-Form-Guard";
pub const NOT_KEPT: &str = "your message could not be kept here: try again in a few minutes";
const MAX_MESSAGE_BYTES: u64 = 64 * 1024;
/// What a client has for its whole request, however slowly it sends.
pub const PATIENCE: Duration = Duration::from_secs(5);
/// Past that many clients who keep us waiting, the first of them leaves for the next one to come in.
pub const MOST_AWAITED: usize = if cfg!(test) { 20 } else { 200 };
/// The system refuses a call when too many files are open: it goes better a moment later.
const PAUSE_AFTER_A_FAILED_CALL: Duration = Duration::from_millis(100);

/// Where the messages go: a mail to yourself, a file, a table.
pub type Keep = dyn Fn(&str) -> io::Result<()> + Send + Sync;

/// Serves the form for ever.
pub fn serve(listener: &TcpListener, guard: Guard, keep: &Arc<Keep>, patience: Duration) -> ! {
    let (guard, awaited) = (Arc::new(Mutex::new(guard)), Arc::new(Awaited::default()));
    loop {
        let Ok((connection, _address)) = listener.accept() else {
            thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
            continue;
        };
        let client = Arc::new(Client { connection, is_sent_away: AtomicBool::new(false) });
        awaited.add(&client);
        let (guard, awaited, keep) = (Arc::clone(&guard), Arc::clone(&awaited), Arc::clone(keep));
        // Each client has its thread: a slow one makes nobody wait.
        thread::spawn(move || {
            if let Err(error) = answer(&client, &awaited, &guard, &*keep, patience) {
                writeln!(io::stderr(), "a client left: {error}").ok(); // nobody may be there to read it
            }
            awaited.remove(&client);
        });
    }
}

struct Client {
    connection: TcpStream,
    /// Said before their connection is closed: Windows does not wake the thread that reads it.
    is_sent_away: AtomicBool,
}

impl Client {
    fn send_away(&self) {
        self.is_sent_away.store(true, Ordering::Release);
        self.connection.shutdown(Shutdown::Both).ok(); // they may have left
    }
}

/// What a client says until a time, or until they are sent away.
struct Said<'client> {
    client: &'client Client,
    reader: TimedReader<&'client TcpStream>,
    end: Instant,
}

impl Read for Said<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        let is_sent_away = || self.client.is_sent_away.load(Ordering::Acquire);
        self.reader.read_unless_left(buffer, left, is_sent_away)
    }
}

/// The clients who keep us waiting, for what they ask and then for their goodbye. The one who came first is at the front.
#[derive(Default)]
struct Awaited(Mutex<VecDeque<Arc<Client>>>);

impl Awaited {
    fn add(&self, client: &Arc<Client>) {
        let mut clients = self.locked();
        clients.push_back(Arc::clone(client));
        let first = if clients.len() > MOST_AWAITED { clients.pop_front() } else { None };
        if let Some(first) = first {
            first.send_away();
        }
    }

    fn remove(&self, client: &Arc<Client>) {
        self.locked().retain(|other| !Arc::ptr_eq(other, client));
    }

    fn locked(&self) -> MutexGuard<'_, VecDeque<Arc<Client>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn answer(
    client: &Arc<Client>,
    awaited: &Awaited,
    guard: &Mutex<Guard>,
    keep: &Keep,
    patience: Duration,
) -> io::Result<()> {
    let connection = &client.connection;
    connection.set_write_timeout(Some(patience))?;
    let reader = TimedReader::new(connection);
    let mut source = BufReader::new(Said { client, reader, end: Instant::now() + patience });
    let message = Message::read(&mut source, MAX_MESSAGE_BYTES);
    awaited.remove(client); // they wait for us now, and keep their place
    let answer = match message {
        Ok(message) => answer_to(&message, guard, keep)?,
        Err(NotRead::Gone(error)) => return Err(error),
        Err(NotRead::Refused { status, reason }) => Answer::text(status, reason.to_owned()),
    };
    write_answer(connection, &answer)?;
    awaited.add(client);
    let_them_read(connection, &mut source);
    Ok(())
}

struct Answer {
    status: &'static str,
    kind: &'static str,
    text: String,
}

impl Answer {
    fn text(status: &'static str, text: String) -> Self {
        Self { status, kind: "text/plain", text }
    }
}

fn answer_to(request: &Message, guard: &Mutex<Guard>, keep: &Keep) -> io::Result<Answer> {
    let first_line = &request.first_line;
    let visitor = &request.header("x-real-ip").unwrap_or_default(); // as Nginx says it
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(io::Error::other)?.as_secs();
    if first_line.starts_with("GET /question ") {
        let Question { text, target } = locked(guard).question(now, visitor);
        let target = hex::encode(&target.to_big_endian_bytes());
        return Ok(Answer::text("200 OK", format!("{text} {target}")));
    }
    if !first_line.starts_with("POST ") {
        return Ok(Answer { status: "200 OK", kind: "text/html", text: PAGE.to_owned() });
    }
    let Ok(body) = str::from_utf8(&request.body) else {
        let words = "this message is not text in UTF-8".to_owned();
        return Ok(Answer::text("400 Bad Request", words));
    };
    let taken = locked(guard).take(body, now, visitor);
    Ok(match taken {
        Ok(message) => match keep(message) {
            Ok(()) => Answer::text("200 OK", "thank you, it is sent".to_owned()),
            // The disk is full, or the folder is gone. The reason is for you, and a sentence for the customer.
            Err(error) => {
                writeln!(io::stderr(), "a message could not be kept: {error}").ok();
                Answer::text("500 Internal Server Error", NOT_KEPT.to_owned())
            }
        },
        // The page knows by this number that it must ask again.
        Err(refusal @ Refusal::PriceWentUp) => Answer::text("409 Conflict", refusal.to_string()),
        Err(refusal) => Answer::text("403 Forbidden", refusal.to_string()),
    })
}

/// A thread that stopped while it held the guard left nothing half done.
fn locked(guard: &Mutex<Guard>) -> MutexGuard<'_, Guard> {
    guard.lock().unwrap_or_else(PoisonError::into_inner)
}

fn write_answer(mut client: &TcpStream, answer: &Answer) -> io::Result<()> {
    let Answer { status, kind, text } = answer;
    let length = text.len();
    write!(client, "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\n")?;
    // A question serves once: nobody on the way keeps it for the next visitor.
    write!(client, "{OUR_HEADER}: 1\r\nCache-Control: no-store\r\n")?;
    write!(client, "Content-Length: {length}\r\nConnection: close\r\n\r\n{text}")
}

/// Does what the page does, for a program that has something to say to the form.
pub fn send(server: &str, message: &str) -> Result<String, Box<dyn Error>> {
    let answer = request(server, "GET /question", "")?;
    let (text, target) = answer.split_once(' ').ok_or("the server gave no question")?;
    let target = hex::decode(target)?.try_into().map_err(|_| "the server gave no target")?;
    let question = Question { text: text.to_owned(), target: U256::from_big_endian_bytes(target) };
    request(server, "POST /send", &stamped(&question, message))
}

pub fn request(server: &str, what: &str, body: &str) -> Result<String, Box<dyn Error>> {
    let connection = TcpStream::connect(server).map_err(|error| format!("{server}: {error}"))?;
    let (mut client, length) = (&connection, body.len());
    write!(client, "{what} HTTP/1.1\r\nHost: {server}\r\nContent-Length: {length}\r\n\r\n{body}")?;
    let patient = Until { client: &connection, end: Instant::now() + 2 * PATIENCE };
    let answer = Message::read(&mut BufReader::new(patient), MAX_MESSAGE_BYTES);
    let answer = answer.map_err(|error| format!("{server}: {error}"))?;
    if answer.header(OUR_HEADER).is_none() {
        return Err(format!("{server}: the form does not answer there: try again later").into());
    }
    let text = String::from_utf8(answer.body)?;
    if answer.first_line.contains(" 200 ") { Ok(text) } else { Err(text.into()) }
}
