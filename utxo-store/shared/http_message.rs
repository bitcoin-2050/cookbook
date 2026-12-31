//! Reads a request of HTTP whole, or says what is wrong with it. One that was cut on its way is an error, and never a shorter request:
//! half of a name is not a name.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt;
use std::io::{self, BufRead, ErrorKind, Read, Take};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

/// The first line and the headers. The cookies of a site come there, and some are long.
const MAX_HEADERS_BYTES: u64 = 16 * 1024;
/// The line before a piece has its length, and nothing else that we need.
const MAX_PIECE_LINE_BYTES: u64 = 1024;
/// What is left of a request that was refused is read up to here.
const MAX_UNREAD_BYTES: u64 = 10_000_000;

/// A request, or an answer.
#[derive(Debug, PartialEq, Eq)]
pub struct Message {
    /// `POST /buy/B12 HTTP/1.1`
    pub first_line: String,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Debug)]
pub enum NotRead {
    /// The client left in the middle, or was too slow. Nobody waits for an answer.
    Gone(io::Error),
    /// To be told to the client.
    Refused { status: &'static str, reason: &'static str },
}

impl fmt::Display for NotRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone(error) => write!(formatter, "{error}"),
            Self::Refused { reason, .. } => formatter.write_str(reason),
        }
    }
}

impl From<io::Error> for NotRead {
    fn from(error: io::Error) -> Self {
        Self::Gone(error)
    }
}

const HEADERS_TOO_LONG: NotRead = NotRead::Refused {
    status: "431 Request Header Fields Too Large",
    reason: "the headers are longer than 16 KB",
};
const TOO_LONG: NotRead =
    NotRead::Refused { status: "413 Content Too Large", reason: "this message is too long" };
const NO_LENGTH: NotRead = NotRead::Refused {
    status: "400 Bad Request",
    reason: "the length of the message is not a number",
};
const BAD_PIECES: NotRead = NotRead::Refused {
    status: "400 Bad Request",
    reason: "the pieces of the message are not as HTTP has them",
};

const CALLED_BY_A_NAME: NotRead = NotRead::Refused {
    status: "421 Misdirected Request",
    reason: "call this program 127.0.0.1 or localhost",
};
const FROM_A_PAGE: NotRead = NotRead::Refused {
    status: "403 Forbidden",
    reason: "programs call this one, and no page of a browser",
};

impl Message {
    pub fn read(source: &mut impl BufRead, most_body_bytes: u64) -> Result<Self, NotRead> {
        let mut lines = source.by_ref().take(MAX_HEADERS_BYTES);
        let first_line = read_line(&mut lines)?.ok_or(HEADERS_TOO_LONG)?;
        let mut headers = Vec::new();
        loop {
            let line = read_line(&mut lines)?.ok_or(HEADERS_TOO_LONG)?;
            if line.is_empty() {
                break;
            }
            let (name, value) = line.split_once(':').unwrap_or_default();
            headers.push((name.to_owned(), value.trim().to_owned()));
        }
        let mut message = Self { first_line, headers, body: Vec::new() };
        message.body = message.read_body(source, most_body_bytes)?;
        Ok(message)
    }

    /// `None` when it did not come. Two of one name are a list (RFC 9110, 5.3): two lengths are then no number, and are refused.
    pub fn header(&self, name: &str) -> Option<String> {
        let headers = self.headers.iter().filter(|(known, _)| known.eq_ignore_ascii_case(name));
        let values: Vec<&str> = headers.map(|(_, value)| value.as_str()).collect();
        (!values.is_empty()).then(|| values.join(", "))
    }

    /// For a program that other programs alone may call. A browser open on this machine reaches it too, for any page that it shows, and says so: a page names its
    /// own site in `Origin` when it sends something, and a site whose name leads to 127.0.0.1 for an instant (DNS rebinding) is named in `Host`.
    pub fn refusal_of_a_page(&self) -> Option<NotRead> {
        if !self.header("host").is_none_or(|host| is_an_address(&host)) {
            return Some(CALLED_BY_A_NAME);
        }
        self.header("origin").map(|_| FROM_A_PAGE)
    }

    fn read_body(&self, source: &mut impl BufRead, most_bytes: u64) -> Result<Vec<u8>, NotRead> {
        let (coding, length) = (self.header("transfer-encoding"), self.header("content-length"));
        match (coding.as_deref(), length) {
            (None, None) => Ok(Vec::new()),
            (None, Some(length)) => {
                let length = length.parse().map_err(|_| NO_LENGTH)?;
                read_exactly(source, length, most_bytes)
            }
            // Many programs send that way what they have not counted.
            (Some(coding), None) if coding.eq_ignore_ascii_case("chunked") => {
                read_pieces(source, most_bytes)
            }
            _ => Err(BAD_PIECES),
        }
    }
}

/// A name as it was before a client put it in an address, where a space, a `+` or an accent is written `%20`, `%2B` or `%C3%A9` (RFC 3986, 2.1).
/// `None` when it is not written so.
pub fn name_in_address(text: &str) -> Option<String> {
    let mut pieces = text.split('%');
    let mut bytes = pieces.next().unwrap_or_default().as_bytes().to_vec();
    for piece in pieces {
        let (digits, rest) = piece.split_at_checked(2)?;
        // `from_str_radix` takes a sign too, and `+5` is no byte.
        let is_byte = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        bytes.push(u8::from_str_radix(digits, 16).ok().filter(|_| is_byte)?);
        bytes.extend(rest.as_bytes());
    }
    String::from_utf8(bytes).ok()
}

/// An address belongs to nobody's site.
fn is_an_address(host: &str) -> bool {
    let name = host.split(':').next().unwrap_or_default();
    host.parse::<SocketAddr>().is_ok()
        || host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok()
        || name.eq_ignore_ascii_case("localhost")
}

/// A line without its end. `None` when there is no room left for the rest of it.
fn read_line(source: &mut Take<impl BufRead>) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    source.read_until(b'\n', &mut line)?;
    if line.ends_with(b"\n") {
        return Ok(Some(String::from_utf8_lossy(&line).trim_end().to_owned()));
    }
    if source.limit() == 0 { Ok(None) } else { Err(ErrorKind::UnexpectedEof.into()) }
}

fn read_exactly(source: &mut impl BufRead, length: u64, most: u64) -> Result<Vec<u8>, NotRead> {
    if length > most {
        return Err(TOO_LONG);
    }
    let mut bytes = Vec::new();
    source.take(length).read_to_end(&mut bytes)?;
    if (bytes.len() as u64) < length {
        return Err(NotRead::Gone(ErrorKind::UnexpectedEof.into()));
    }
    Ok(bytes)
}

/// Each piece comes after its length, in hexadecimal. One of length 0 ends the message (RFC 9112, 7.1).
fn read_pieces(source: &mut impl BufRead, most_bytes: u64) -> Result<Vec<u8>, NotRead> {
    let mut body = Vec::new();
    loop {
        let length = read_piece_line(source)?;
        let length = length.split(';').next().unwrap_or_default().trim();
        let length = u64::from_str_radix(length, 16).map_err(|_| BAD_PIECES)?;
        if length == 0 {
            while !read_piece_line(source)?.is_empty() {} // headers may follow the last piece
            return Ok(body);
        }
        let room = most_bytes - body.len() as u64;
        body.extend(read_exactly(source, length, room)?);
        if !read_piece_line(source)?.is_empty() {
            return Err(BAD_PIECES);
        }
    }
}

fn read_piece_line(source: &mut impl BufRead) -> Result<String, NotRead> {
    read_line(&mut source.take(MAX_PIECE_LINE_BYTES))?.ok_or(BAD_PIECES)
}

/// Call it after the answer to a request that was refused. Closed on what the client still sends, the connection would be cut, and the client
/// would never read why.
pub fn let_them_read(client: &TcpStream, source: &mut impl BufRead) {
    // One who has left needs nothing more.
    if client.shutdown(Shutdown::Write).is_ok() {
        io::copy(&mut source.take(MAX_UNREAD_BYTES), &mut io::sink()).ok();
    }
}

/// A connection that is read until a time, and not one byte later: a letter every four seconds keeps nobody.
pub struct Until<'client> {
    pub client: &'client TcpStream,
    pub end: Instant,
}

impl Read for Until<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left: Duration = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        // Some systems refuse it once the other side has closed: there is nothing to wait for then.
        self.client.set_read_timeout(Some(left)).ok();
        self.client.read(buffer).map_err(|error| match error.kind() {
            ErrorKind::WouldBlock => ErrorKind::TimedOut.into(), // in the words of a system that has only these
            _ => error,
        })
    }
}
