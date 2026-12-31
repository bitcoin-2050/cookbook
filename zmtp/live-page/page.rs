//! A web page where each message appears when it comes. The browser holds one connection, and the messages go down it as server-sent
//! events: no library on either side.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PAGE: &str = include_str!("page.html");
/// What somebody who opens the page sees at once.
const KEPT_LINES: usize = 100;
/// What a visitor has for their whole request, however slowly they send it.
const PATIENCE: Duration = Duration::from_secs(10);
const LARGEST_REQUEST_BYTES: u64 = 16 * 1024;
/// A sign of life goes down the line at least that often: this is how we see that a visitor left, and that a place is free.
const TIME_BETWEEN_SIGNS: Duration = Duration::from_secs(5);
/// A thread for each. For more, let your web server send the page to several of these programs.
const MOST_VISITORS: usize = 500;
const UNKNOWN_NAME: &str =
    "this program answers to 127.0.0.1 and localhost alone: let your web server call it so\n";
const PAUSE_AFTER_A_FAILED_CALL: Duration = Duration::from_millis(100);

/// Before the lines. The last word but one asks Nginx to pass each of them at once.
const START_OF_THE_NEWS: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
                                 X-Accel-Buffering: no\r\nConnection: close\r\n\r\n";

/// Lines go down this connection as they come, until the visitor leaves.
fn send_news(mut visitor: &TcpStream, board: &Board, mut next_line: u64) -> io::Result<()> {
    visitor.write_all(START_OF_THE_NEWS.as_bytes())?;
    loop {
        let (first, lines) = board.from(next_line, TIME_BETWEEN_SIGNS);
        if lines.is_empty() {
            visitor.write_all(b":\n\n")?; // nothing, in this language
            continue;
        }
        let mut events = BufWriter::new(visitor);
        if next_line > 0 && first > next_line {
            // A visitor on a slow line, or one who was away for long.
            let missed = match first - next_line {
                1 => "(1 message was missed)".to_owned(),
                count => format!("({count} messages were missed)"),
            };
            events.write_all(board.event(first - 1, &missed).as_bytes())?;
        }
        for (number, line) in (first..).zip(lines) {
            events.write_all(board.event(number, &line).as_bytes())?;
            next_line = number + 1;
        }
        events.flush()?;
    }
}

/// The last lines, each with its number.
#[derive(Default)]
struct Lines {
    /// The same ones for every visitor: five hundred on slow lines do not hold a copy each.
    kept: VecDeque<Arc<str>>,
    /// How many there were, those that are gone included.
    count: u64,
}

struct Shared {
    /// The time when the program started: the numbers of the lines begin again then.
    start: String,
    lines: Mutex<Lines>,
    added: Condvar,
    visitors: AtomicUsize,
}

#[derive(Clone)]
pub struct Board(Arc<Shared>);

impl Default for Board {
    fn default() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self(Arc::new(Shared {
            start: now.as_nanos().to_string(),
            lines: Mutex::default(),
            added: Condvar::new(),
            visitors: AtomicUsize::new(0),
        }))
    }
}

impl Board {
    /// Shows a line to every visitor, those who come later included.
    pub fn add(&self, line: String) {
        let mut lines = self.lock();
        if lines.kept.len() == KEPT_LINES {
            lines.kept.pop_front();
        }
        lines.kept.push_back(line.into());
        lines.count += 1;
        self.0.added.notify_all();
    }

    /// The lines from this number on, once there is one, or none after a while. A slow visitor misses those that are gone.
    fn from(&self, number: u64, patience: Duration) -> (u64, Vec<Arc<str>>) {
        let lines = self.lock();
        let (lines, _) = self
            .0
            .added
            .wait_timeout_while(lines, patience, |lines| lines.count == number)
            .unwrap_or_else(PoisonError::into_inner);
        let first_kept = lines.count - lines.kept.len() as u64;
        let first = number.max(first_kept);
        let already_seen = usize::try_from(first - first_kept).unwrap_or(usize::MAX);
        (first, lines.kept.iter().skip(already_seen).cloned().collect())
    }

    /// The line that a browser wants next, when it had this one last. If it knew an earlier start of this program, it has seen nothing yet.
    fn line_after(&self, last_seen: &str) -> u64 {
        let number = last_seen.strip_prefix(&self.0.start).and_then(|rest| rest.strip_prefix('-'));
        let next = number.and_then(|number| number.parse::<u64>().ok()?.checked_add(1));
        next.filter(|next| *next <= self.lock().count).unwrap_or_default()
    }

    /// A message of several lines stays one: each of its lines says that it goes on.
    fn event(&self, number: u64, message: &str) -> String {
        let data: String =
            message.split(['\n', '\r']).map(|line| format!("data: {line}\n")).collect();
        format!("id: {}-{number}\n{data}\n", self.0.start)
    }

    fn lock(&self) -> MutexGuard<'_, Lines> {
        self.0.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Answers for ever, a thread for each visitor: a slow one makes nobody wait.
pub fn serve(listener: &TcpListener, board: &Board) -> ! {
    loop {
        let Ok((visitor, _address)) = listener.accept() else {
            thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
            continue;
        };
        let board = board.clone();
        thread::spawn(move || {
            let visitors = board.0.visitors.fetch_add(1, Ordering::Relaxed);
            // An error is a visitor who left.
            let _ = answer(&visitor, &board, visitors < MOST_VISITORS);
            board.0.visitors.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

fn answer(mut visitor: &TcpStream, board: &Board, has_room: bool) -> io::Result<()> {
    visitor.set_write_timeout(Some(PATIENCE))?;
    let mut connection = Until { connection: visitor, end: Instant::now() + PATIENCE };
    let mut request = BufReader::new(connection.by_ref().take(LARGEST_REQUEST_BYTES));
    let Request { method, path, host, last_seen } = read_request(&mut request)?;
    let (status, body) = match (method.as_str(), path.as_str()) {
        _ if !has_room => ("503 Service Unavailable", "too many visitors: come back later\n"),
        _ if !is_an_address(&host) => ("421 Misdirected Request", UNKNOWN_NAME),
        ("GET", "/news") => return send_news(visitor, board, board.line_after(&last_seen)),
        ("HEAD", "/news") => return visitor.write_all(START_OF_THE_NEWS.as_bytes()),
        ("GET" | "HEAD", "/") => ("200 OK", PAGE),
        ("GET" | "HEAD", _) => ("404 Not Found", "there is one page here: /\n"),
        _ => ("405 Method Not Allowed", "this page is only to be read\n"),
    };
    let kind = if body == PAGE { "text/html" } else { "text/plain" };
    write!(visitor, "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\n")?;
    write!(visitor, "Content-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    if method != "HEAD" {
        visitor.write_all(body.as_bytes())?; // `HEAD` asks for the start alone, to know whether the page is there (RFC 9110, 9.3.2)
    }
    // What is left of the request is read, however long it is, or the visitor would lose the answer.
    visitor.shutdown(Shutdown::Write)?;
    io::copy(&mut connection, &mut io::sink())?;
    Ok(())
}

/// Somebody who owns a site may make its name lead to 127.0.0.1 for an instant. Their page would then read this one, in the browser of a person who sits here, and
/// the browser says their name in `Host`. An address belongs to nobody's site. A program that is no browser may say nothing.
fn is_an_address(host: &str) -> bool {
    let name = host.split(':').next().unwrap_or_default();
    let is_a_number = |text: &str| text.trim_matches(['[', ']']).parse::<IpAddr>().is_ok();
    host.is_empty()
        || name.eq_ignore_ascii_case("localhost")
        || is_a_number(host)
        || host.parse::<SocketAddr>().is_ok()
}

struct Request {
    method: String,
    /// Without what follows a `?`.
    path: String,
    /// The name or the address that the visitor called.
    host: String,
    /// A browser that calls again says which line it had last, in a header. The page says it in the address, `/news?after=`, when it is the
    /// one that calls again.
    last_seen: String,
}

fn read_request(request: &mut impl BufRead) -> io::Result<Request> {
    let mut lines = request.lines();
    let first = lines.next().ok_or(io::ErrorKind::UnexpectedEof)??;
    let mut words = first.split(' ');
    let method = words.next().unwrap_or_default().to_owned();
    let address = words.next().unwrap_or_default();
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let path = path.to_owned();
    let mut last_seen = query.strip_prefix("after=").unwrap_or_default().to_owned();
    let mut host = String::new();
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap_or_default();
        if name.eq_ignore_ascii_case("last-event-id") {
            value.trim().clone_into(&mut last_seen);
        }
        if name.eq_ignore_ascii_case("host") {
            value.trim().clone_into(&mut host);
        }
    }
    Ok(Request { method, path, host, last_seen })
}

/// A connection that is read until a time, and not one byte later: a letter every nine seconds keeps nobody.
struct Until<'connection> {
    connection: &'connection TcpStream,
    end: Instant,
}

impl Read for Until<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        // Some systems refuse it once the other side has closed: there is nothing to wait for then.
        self.connection.set_read_timeout(Some(left)).ok();
        self.connection.read(buffer)
    }
}
