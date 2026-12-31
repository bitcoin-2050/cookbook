//! A small web server around a recipe. A visitor who is slow, or silent, or a thousand at once, does not stop it for the others: each has
//! some time, that goes by while we wait for them, and that the bytes they give or take bring back. When there is no place left, whoever has been silent for the
//! longest time gives theirs.
//!
//! It speaks to this computer alone, and encrypts nothing: Nginx or Caddy, on the same computer, bring the visitors and HTTPS.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Take, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_timed_stream::TimedReader;

const HOME: &str = "127.0.0.1:8080";
const OPEN: &str = "--open-to-the-network";
const MOST_VISITORS: usize = if cfg!(test) { 60 } else { 500 };
const MAX_HEADERS_BYTES: u64 = 16 * 1024;
/// The line before a piece of a file has its length, and nothing else that we need.
const MAX_PIECE_LINE_BYTES: u64 = 1024;
/// What a visitor has to say what they want, and then to begin to take the answer.
pub const PATIENCE: Duration = Duration::from_secs(10);
/// A file on its way takes longer. That many bytes bring back a second: a letter every nine seconds keeps nobody.
const SLOWEST_BYTES_PER_SECOND: f64 = 20_000.0;
/// Pieces that the slowest line takes in a second or two: each of them brings its time back.
const MOST_WRITTEN_AT_ONCE: usize = 32 * 1024;
/// The clock of a system may be a little early.
const A_MOMENT: Duration = Duration::from_millis(50);
/// Whoever was fast has no more than this in advance, and may then stop for as long: a phone in a tunnel.
pub const LONGEST_SILENCE: Duration = Duration::from_secs(if cfg!(test) { 15 } else { 60 });
/// What is left of a request that was refused is read up to here, so that the visitor hears why.
const MAX_UNREAD_BYTES: u64 = 32 << 20;
const PAUSE_AFTER_A_FAILURE: Duration = Duration::from_millis(10);

/// The last arguments of the program: nothing, or an address of this computer. Any other one needs the option.
pub fn listen(arguments: &[OsString]) -> Result<TcpListener, Box<dyn Error>> {
    let (address, is_open) = match arguments {
        [] => (HOME.into(), false),
        [address] => (address.to_string_lossy(), false),
        [address, option] if option == OPEN => (address.to_string_lossy(), true),
        _ => return Err(format!("after an address comes {OPEN}, or nothing").into()),
    };
    let address: SocketAddr =
        address.parse().map_err(|_| format!("{address}: an address is written {HOME}"))?;
    if !address.ip().is_loopback() && !is_open {
        return Err(format!(
            "{address}: other computers would reach this program, and it encrypts nothing. Keep it on \
             {HOME}, behind Nginx or Caddy, or add {OPEN}"
        )
        .into());
    }
    Ok(TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?)
}

/// For a program that knows the names of its site: an address and its option, then these names.
pub fn address_and_names(arguments: &[OsString]) -> (&[OsString], Vec<String>) {
    let count = match arguments {
        [_, option, ..] if option == OPEN => 2,
        _ => arguments.len().min(1),
    };
    let (address, names) = arguments.split_at(count);
    (address, names.iter().map(|name| name.to_string_lossy().into_owned()).collect())
}

/// The same answers, for those who call this program by an address, by `localhost` or by one of these names. Somebody who owns a site may make its
/// name lead to 127.0.0.1 for an instant (DNS rebinding): their page, in a browser of this machine, would read what is shown here to you alone. The browser says
/// their name in `Host`.
pub fn for_names(
    names: Vec<String>,
    answer: impl Fn(Request<'_>) -> io::Result<String>,
) -> impl Fn(Request<'_>) -> io::Result<String> {
    move |request| {
        if is_ours(request.header("host"), &names) {
            return answer(request);
        }
        let line =
            format!("{} {}: 421, called {}", request.method, request.path, request.header("host"));
        request.answer(
            "421 Misdirected Request",
            &[("Content-Type", "text/plain; charset=utf-8")],
            b"this name is not one of those that the program was given when it started\n",
        )?;
        Ok(line)
    }
}

/// An address belongs to nobody's site. A program that is no browser may say nothing.
fn is_ours(host: &str, names: &[String]) -> bool {
    let is_an_address = host.parse::<SocketAddr>().is_ok()
        || host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok();
    let name = host.split(':').next().unwrap_or_default().trim_end_matches('.');
    let is_known = |known: &str| known.eq_ignore_ascii_case(name);
    host.is_empty()
        || is_an_address
        || is_known("localhost")
        || names.iter().any(|known| is_known(known))
}

/// Answers for ever, with a thread for each visitor. `answer` gives the line to print of it.
pub fn serve(
    listener: &TcpListener,
    answer: impl Fn(Request<'_>) -> io::Result<String> + Send + Sync + 'static,
) -> ! {
    let answer = Arc::new(answer);
    welcome(listener, MOST_VISITORS, move |visitor| {
        let answered = match Request::read(visitor) {
            Ok(request) => answer(request),
            Err(error) => visitor.refuse_because_of(error),
        };
        let line = answered.unwrap_or_else(|error| format!("a visitor left: {error}"));
        writeln!(io::stdout(), "{line}").ok();
    })
}

/// Lets the visitors in for ever, a thread for each.
pub fn welcome(
    listener: &TcpListener,
    most_visitors: usize,
    receive: impl Fn(&Visitor) + Clone + Send + 'static,
) -> ! {
    let room = Room::default();
    loop {
        // Are there two files left, for the next one and for what they will ask? Some systems throw away a visitor whom a program could
        // not take.
        let spare = (listener.try_clone(), listener.try_clone());
        let has_room = spare.0.is_ok() && spare.1.is_ok();
        drop(spare);
        let next = if has_room { listener.accept().ok() } else { None };
        let Some((connection, _)) = next else {
            room.send_one_away();
            thread::sleep(PAUSE_AFTER_A_FAILURE);
            continue;
        };
        let seat = room.enter(connection, most_visitors);
        let receive = receive.clone();
        if thread::Builder::new().spawn(move || receive(&seat)).is_err() {
            room.send_one_away(); // the system has no thread left: this one is let go too
        }
    }
}

/// Those who are here.
#[derive(Clone, Default)]
struct Room(Arc<Mutex<Vec<Arc<Visitor>>>>);

/// The place of a visitor. It is free once this goes.
struct Seat {
    room: Room,
    visitor: Arc<Visitor>,
}

impl Room {
    fn enter(&self, connection: TcpStream, most_visitors: usize) -> Seat {
        if self.visitors().len() >= most_visitors {
            self.send_one_away();
        }
        let visitor = Arc::new(Visitor::new(connection));
        self.visitors().push(Arc::clone(&visitor));
        Seat { room: self.clone(), visitor }
    }

    /// The one who has made us wait for the longest time. Whoever waits for our answer comes after them.
    fn send_one_away(&self) {
        let mut visitors = self.visitors();
        let silent = (0..visitors.len()).min_by_key(|place| {
            let time = visitors[*place].time();
            (!time.is_awaited, time.silent_since)
        });
        if let Some(place) = silent {
            visitors.swap_remove(place).send_away();
        }
    }

    fn visitors(&self) -> MutexGuard<'_, Vec<Arc<Visitor>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Deref for Seat {
    type Target = Visitor;

    fn deref(&self) -> &Visitor {
        &self.visitor
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.room.visitors().retain(|other| !Arc::ptr_eq(other, &self.visitor));
    }
}

/// Why a visitor is told no. The errors of a request have one inside, when somebody is still there to hear it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub status: &'static str,
    pub reason: String,
}

impl Refused {
    pub fn of(error: &io::Error) -> Option<&Self> {
        error.get_ref().and_then(|inside| inside.downcast_ref())
    }

    fn error(kind: ErrorKind, status: &'static str, reason: impl Into<String>) -> io::Error {
        io::Error::new(kind, Self { status, reason: reason.into() })
    }

    pub fn bad_request(reason: impl Into<String>) -> io::Error {
        Self::error(ErrorKind::InvalidData, "400 Bad Request", reason)
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl Error for Refused {}

/// A connection that is read, or written, for as long as the visitor has time left, and not one second longer.
pub struct Visitor {
    pub connection: TcpStream,
    time: Mutex<Time>,
    /// Said before their connection is closed: Windows does not wake the thread that reads it.
    is_sent_away: AtomicBool,
}

struct Time {
    left: Duration,
    /// Since when they have moved nothing, and whether it is them that we wait for.
    silent_since: Instant,
    is_awaited: bool,
}

impl Visitor {
    pub fn new(connection: TcpStream) -> Self {
        let time = Time { left: PATIENCE, silent_since: Instant::now(), is_awaited: true };
        Self { connection, time: Mutex::new(time), is_sent_away: AtomicBool::new(false) }
    }

    /// Ends all that is read from them, and written to them, by any thread.
    pub fn send_away(&self) {
        self.is_sent_away.store(true, Ordering::Release);
        self.connection.shutdown(Shutdown::Both).ok(); // they may have left
    }

    /// For something new to say or to take.
    pub fn give_time(&self, time: Duration) {
        let mut own = self.time();
        own.left = own.left.max(time);
        own.silent_since = Instant::now();
    }

    /// Tells them why, then lets them go.
    pub fn refuse(&self, status: &str, reason: &str) -> io::Result<()> {
        let length = reason.len() + 1;
        let headers = "Content-Type: text/plain; charset=utf-8\r\nConnection: close";
        let answer =
            format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n{headers}\r\n\r\n{reason}\n");
        self.give_time(PATIENCE);
        (&*self).write_all(answer.as_bytes())?;
        self.end()
    }

    /// The same, for an error of a request. It comes back when nobody is there any more.
    pub fn refuse_because_of(&self, error: io::Error) -> io::Result<String> {
        let Some(Refused { status, reason }) = Refused::of(&error) else {
            return Err(error);
        };
        self.refuse(status, reason)?;
        Ok(format!("{status}: {reason}"))
    }

    /// Once everything is said. Closed on what they still send, the connection would be cut, and they would never read the answer.
    pub fn end(&self) -> io::Result<()> {
        self.connection.shutdown(Shutdown::Write)?;
        self.give_time(PATIENCE);
        io::copy(&mut self.take(MAX_UNREAD_BYTES), &mut io::sink()).ok();
        Ok(())
    }

    fn time(&self) -> MutexGuard<'_, Time> {
        self.time.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for them, and counts this time alone: what a slow disk or a long work takes is not their fault.
    fn wait(&self, act: impl FnOnce(Duration) -> io::Result<usize>) -> io::Result<usize> {
        let left = self.time().left;
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        self.time().is_awaited = true;
        let start = Instant::now();
        let outcome = act(left);
        let waited = start.elapsed();
        let mut own = self.time();
        own.is_awaited = false;
        own.left = own.left.saturating_sub(waited);
        // When the time is over, a system says how much of the piece it could still keep: the visitor has read none of it.
        let is_in_time = waited + A_MOMENT < left;
        let bytes = outcome.as_ref().map_or(0, |bytes| *bytes);
        if bytes > 0 && is_in_time {
            let brought_back = Duration::from_secs_f64(bytes as f64 / SLOWEST_BYTES_PER_SECOND);
            own.left = (own.left + brought_back).min(LONGEST_SILENCE);
            own.silent_since = Instant::now();
        }
        outcome
    }
}

impl Read for &Visitor {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.wait(|time| {
            let is_sent_away = || self.is_sent_away.load(Ordering::Acquire);
            TimedReader::new(&self.connection).read_unless_left(buffer, time, is_sent_away)
        })
    }
}

impl Write for &Visitor {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let few = &bytes[..bytes.len().min(MOST_WRITTEN_AT_ONCE)];
        self.wait(|time| {
            self.connection.set_write_timeout(Some(time)).ok();
            (&self.connection).write(few)
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct Request<'visitor> {
    /// `GET`, `HEAD`, `POST`.
    pub method: String,
    /// Without what follows a `?`.
    pub path: String,
    /// What follows it.
    pub query: String,
    headers: Vec<(String, String)>,
    /// They send their file once we say that we take it.
    waits_for_us: bool,
    source: BufReader<&'visitor Visitor>,
}

impl<'visitor> Request<'visitor> {
    pub fn read(visitor: &'visitor Visitor) -> io::Result<Self> {
        let mut source = BufReader::new(visitor);
        let mut lines = (&mut source).take(MAX_HEADERS_BYTES);

        let first_line = read_text_line(&mut lines)?;
        let mut words = first_line.split(' ');
        let method = words.next().unwrap_or_default().to_owned();
        let target = words.next().unwrap_or_default();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let (path, query) = (path.to_owned(), query.to_owned());
        let knows_continue = words.next() == Some("HTTP/1.1");

        let mut headers = Vec::new();
        loop {
            let line = read_text_line(&mut lines)?;
            if line.is_empty() {
                let mut request =
                    Self { method, path, query, headers, waits_for_us: false, source };
                let asks = request.header("expect").eq_ignore_ascii_case("100-continue");
                request.waits_for_us = knows_continue && asks;
                return Ok(request);
            }
            let no_colon = || Refused::bad_request("a header has no colon");
            let (name, value) = line.split_once(':').ok_or_else(no_colon)?;
            add_header(&mut headers, name, value.trim());
        }
    }

    /// Nothing when the visitor did not send it.
    pub fn header(&self, name: &str) -> &str {
        let header = self.headers.iter().find(|(known, _)| known.eq_ignore_ascii_case(name));
        header.map_or("", |(_, value)| value)
    }

    /// The file that comes with the request, `most_bytes` long at most. `Refused::of` its errors, here or while it is read, says what to answer.
    pub fn body(&mut self, most_bytes: u64) -> io::Result<Body<&mut BufReader<&'visitor Visitor>>> {
        let (coding, length) = (self.header("transfer-encoding"), self.header("content-length"));
        let is_a_number = !length.is_empty() && length.bytes().all(|byte| byte.is_ascii_digit());
        let length = match (coding, length) {
            ("", "") => {
                let reason = "the length of the file is missing";
                return Err(Refused::error(ErrorKind::InvalidData, "411 Length Required", reason));
            }
            ("", length) if is_a_number => Some(length.parse().unwrap_or(u64::MAX)),
            // Two of them make a list.
            ("", length) => {
                let reason = format!("the length of the file is not a number: {length}");
                return Err(Refused::bad_request(reason));
            }
            (coding, "") if coding.eq_ignore_ascii_case("chunked") => None,
            _ => return Err(Refused::bad_request("nobody knows where this file ends")),
        };
        if length.is_some_and(|length| length > most_bytes) {
            return Err(too_long(most_bytes));
        }

        let mut visitor = *self.source.get_ref();
        visitor.give_time(PATIENCE);
        // `curl` asks before it sends a large file, and waits a second for nothing when nobody answers (RFC 9110, 10.1.1).
        if std::mem::take(&mut self.waits_for_us) && self.source.buffer().is_empty() {
            visitor.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").ok(); // if they have left, reading says it
        }
        let source = &mut self.source;
        Ok(match length {
            Some(left) => Body::Counted { source, left },
            None => Body::in_pieces(source, most_bytes),
        })
    }

    /// Sends a whole answer.
    pub fn answer(self, status: &str, headers: &[(&str, &str)], content: &[u8]) -> io::Result<()> {
        self.stream(status, headers, content.len() as u64, content)
    }

    /// Sends `length` bytes of `content`, as they are read. `HEAD` asks for what `GET` would give, without the content.
    pub fn stream(
        self,
        status: &str,
        headers: &[(&str, &str)],
        length: u64,
        content: impl Read,
    ) -> io::Result<()> {
        let headers: String =
            headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {length}\r\n{headers}Connection: close\r\n\r\n"
        );

        let mut visitor = *self.source.get_ref();
        visitor.give_time(PATIENCE);
        visitor.write_all(answer.as_bytes())?;
        if self.method != "HEAD" {
            io::copy(&mut content.take(length), &mut visitor)?;
        }
        visitor.end()
    }
}

/// One that comes on several lines is one list (RFC 9110, 5.3).
fn add_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    match headers.iter_mut().find(|(known, _)| known.eq_ignore_ascii_case(name)) {
        Some((_, before)) => before.extend([", ", value]),
        None => headers.push((name.to_owned(), value.to_owned())),
    }
}

/// What comes behind the headers, whichever way the other side says where it ends. One that stops before is an error, and never a shorter file.
pub enum Body<Source> {
    Counted {
        source: Source,
        left: u64,
    },
    /// `curl -T -` and many programs send that way what they have not counted (RFC 9112, 7.1).
    InPieces {
        source: Source,
        left: u64,
        is_first: bool,
        most_bytes: u64,
        /// For the pieces that did not come yet.
        room: u64,
    },
    UntilTheEnd(Source),
}

impl<Source: BufRead> Body<Source> {
    pub fn in_pieces(source: Source, most_bytes: u64) -> Self {
        Self::InPieces { source, left: 0, is_first: true, most_bytes, room: most_bytes }
    }
}

impl<Source: BufRead> Read for Body<Source> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let (source, left) = match self {
            Body::UntilTheEnd(source) => return source.read(buffer),
            Body::Counted { source, left } => (source, left),
            Body::InPieces { source, left, is_first, most_bytes, room } => {
                if *left == 0 {
                    *left = next_piece_length(source, *is_first)?;
                    *is_first = false;
                    *room = room.checked_sub(*left).ok_or_else(|| too_long(*most_bytes))?;
                }
                (source, left)
            }
        };
        if *left == 0 || buffer.is_empty() {
            return Ok(0);
        }
        let count = source.take(*left).read(buffer).map_err(told_if_slow)?;
        if count == 0 {
            return Err(cut());
        }
        *left -= count as u64;
        Ok(count)
    }
}

/// A line gives the length of a piece, in hexadecimal; zero, then an empty line, end the file.
fn next_piece_length(source: &mut impl BufRead, is_first: bool) -> io::Result<u64> {
    let wrong = || Refused::bad_request("the pieces of the file are not as HTTP has them");
    let mut line = || match read_line(&mut source.by_ref().take(MAX_PIECE_LINE_BYTES)) {
        Ok(line) => line.ok_or_else(cut),
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => Err(cut()),
        Err(error) if Refused::of(&error).is_some() => Err(wrong()),
        Err(error) => Err(told_if_slow(error)),
    };
    if !is_first && !line()?.is_empty() {
        return Err(wrong());
    }
    let length = line()?;
    let length = length.split(|byte| *byte == b';').next().unwrap_or_default().trim_ascii();
    if length.is_empty() || !length.iter().all(u8::is_ascii_hexdigit) {
        return Err(wrong());
    }
    let length = str::from_utf8(length).ok().and_then(|text| u64::from_str_radix(text, 16).ok());
    let length = length.ok_or_else(wrong)?;
    if length == 0 {
        while !line()?.is_empty() {} // headers may follow the last piece
    }
    Ok(length)
}

fn told_if_slow(error: io::Error) -> io::Error {
    match error.kind() {
        kind @ (ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
            Refused::error(kind, "408 Request Timeout", "the file came too slowly")
        }
        _ => error,
    }
}

fn cut() -> io::Error {
    let reason = "the end of the file did not come";
    Refused::error(ErrorKind::UnexpectedEof, "400 Bad Request", reason)
}

fn too_long(most_bytes: u64) -> io::Error {
    let reason = format!("send {most_bytes} bytes at most");
    Refused::error(ErrorKind::InvalidData, "413 Content Too Large", reason)
}

/// `my%20film.mp4` in an address is `my film.mp4`: a browser writes that way what is not a letter of English.
pub fn text_of(path: &str) -> String {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((byte, after)) = rest.split_first() {
        let digits = after.get(..2).filter(|_| *byte == b'%');
        let digits = digits.and_then(|digits| str::from_utf8(digits).ok());
        if let Some(byte) = digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            bytes.push(byte);
            rest = &after[2..];
        } else {
            bytes.push(*byte);
            rest = after;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A line without its end, or `None` when there is nothing more. One that needs more room than there is left is refused.
pub fn read_line(source: &mut Take<impl BufRead>) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    if source.read_until(b'\n', &mut line)? == 0 && source.limit() > 0 {
        return Ok(None);
    }
    if line.pop() != Some(b'\n') {
        if source.limit() > 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        let status = "431 Request Header Fields Too Large";
        return Err(Refused::error(ErrorKind::InvalidData, status, "the headers are too long"));
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    Ok(Some(line))
}

/// Bytes that are not text never stop the server, and a line that we print does not move the cursor.
fn read_text_line(source: &mut Take<impl BufRead>) -> io::Result<String> {
    let line = read_line(source)?.ok_or(ErrorKind::UnexpectedEof)?;
    Ok(String::from_utf8_lossy(&line).trim_end().replace(char::is_control, "?"))
}
