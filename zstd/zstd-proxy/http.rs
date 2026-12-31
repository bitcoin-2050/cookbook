//! As much of HTTP/1.1 as it takes to pass a request and an answer on: their headers, and bodies in chunks.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::borrow::Cow;
use std::io::{self, BufRead, ErrorKind, Read, Write};

use crate::web::{Body, Refused, read_line};

/// More than any server accepts.
const MAX_HEAD_BYTES: u64 = 64 * 1024;

/// The first line and the headers of a request or of an answer. The values stay the bytes that came.
pub(crate) struct Head {
    pub(crate) first_line: Vec<u8>,
    fields: Vec<(String, Vec<u8>)>,
    /// A header went on over a second line: an old way, that is given back on one.
    is_folded: bool,
}

impl Head {
    /// `None` when the other side closes before it says anything.
    pub(crate) fn read(source: &mut impl BufRead) -> io::Result<Option<Head>> {
        let mut source = source.take(MAX_HEAD_BYTES);
        let Some(first_line) = read_line(&mut source)? else {
            return Ok(None);
        };
        let mut fields: Vec<(String, Vec<u8>)> = Vec::new();
        let mut is_folded = false;
        loop {
            let line = read_line(&mut source)?.ok_or(ErrorKind::UnexpectedEof)?;
            if line.is_empty() {
                return Ok(Some(Head { first_line, fields, is_folded }));
            }
            if let (Some((_, before)), [b' ' | b'\t', ..]) = (fields.last_mut(), line.as_slice()) {
                before.extend([b" ", line.trim_ascii()].concat()); // RFC 9112, 5.2
                is_folded = true;
                continue;
            }
            let wrong = || Refused::bad_request("a header has no name, or no colon");
            let colon = line.iter().position(|byte| *byte == b':').ok_or_else(wrong)?;
            let (name, value) = (&line[..colon], &line[colon + 1..]);
            let name = str::from_utf8(name).map_err(|_| wrong())?.to_owned();
            fields.push((name, value.trim_ascii().to_vec()));
        }
    }

    /// Whether every server reads this request in the same way (RFC 9112, 5.1, 6.1 and 6.3). In the others, somebody hides a header or a second
    /// request: `X-Forwarded-For : 10.0.0.1`, with a space, is one name for us and another one for the server behind.
    pub(crate) fn is_a_clear_request(&self) -> bool {
        let is_text =
            |bytes: &[u8]| !bytes.iter().any(|byte| byte.is_ascii_control() && *byte != b'\t');
        let line = String::from_utf8_lossy(&self.first_line);
        let words: Vec<&str> = line.split(' ').collect();
        let [_, _, version @ ("HTTP/1.1" | "HTTP/1.0")] = words[..] else {
            return false;
        };
        let are_fields = self.fields.iter().all(|(name, value)| is_token(name) && is_text(value));
        let has_one_host = self.values("host").count() <= 1;
        let has_one_length = match (self.value("transfer-encoding"), self.value("content-length")) {
            (Some(coding), None) => coding.eq_ignore_ascii_case("chunked") && version == "HTTP/1.1",
            (Some(_), Some(_)) => false,
            (None, length) => length.is_none_or(|length| is_a_length(&length)),
        };
        let is_plain = is_text(&self.first_line) && are_fields && !self.is_folded;
        is_plain && has_one_host && has_one_length
    }

    fn values<'head>(&'head self, name: &'head str) -> impl Iterator<Item = Cow<'head, str>> {
        let fields = self.fields.iter().filter(move |(known, _)| known.eq_ignore_ascii_case(name));
        fields.map(|(_, value)| String::from_utf8_lossy(value))
    }

    /// `None` when there is none. A header that comes on several lines is one list (RFC 9110, 5.3).
    pub(crate) fn value(&self, name: &str) -> Option<String> {
        let values: Vec<Cow<'_, str>> = self.values(name).collect();
        (!values.is_empty()).then(|| values.join(", "))
    }

    /// `keep-alive, Upgrade` has the word `upgrade`.
    pub(crate) fn has_word(&self, name: &str, word: &str) -> bool {
        self.values(name)
            .any(|list| list.split(',').any(|known| known.trim().eq_ignore_ascii_case(word)))
    }

    /// Of an answer: `HTTP/1.1 200 OK`. Zero when there is none.
    pub(crate) fn status(&self) -> u16 {
        let line = String::from_utf8_lossy(&self.first_line);
        line.split(' ').nth(1).and_then(|status| status.parse().ok()).unwrap_or(0)
    }

    /// What passes an answer on speaks its own HTTP, and not that of the server: a browser reads the chunks of an HTTP/1.1 alone.
    pub(crate) fn speak_http_1_1(&mut self) {
        if self.first_line.starts_with(b"HTTP/1.0 ") {
            self.first_line[..8].copy_from_slice(b"HTTP/1.1");
        }
    }

    pub(crate) fn remove(&mut self, name: &str) {
        self.remove_if(|known| known.eq_ignore_ascii_case(name));
    }

    pub(crate) fn remove_if(&mut self, is_unwanted: impl Fn(&str) -> bool) {
        self.fields.retain(|(known, _)| !is_unwanted(known));
    }

    pub(crate) fn add(&mut self, name: &str, value: &str) {
        self.fields.push((name.to_owned(), value.as_bytes().to_vec()));
    }

    pub(crate) fn set(&mut self, name: &str, value: &str) {
        self.remove(name);
        self.add(name, value);
    }

    /// Of a request: it has none when it does not say how long it is.
    pub(crate) fn has_a_body(&self) -> bool {
        self.fields.iter().any(|(name, _)| {
            name.eq_ignore_ascii_case("transfer-encoding")
                || name.eq_ignore_ascii_case("content-length")
        })
    }

    /// What comes behind an answer, which may go on until the server closes. `None` when its length is no number.
    pub(crate) fn body<Source: BufRead>(&self, source: Source) -> Option<Body<Source>> {
        let coding = self.value("transfer-encoding");
        if coding.is_some_and(|coding| coding.eq_ignore_ascii_case("chunked")) {
            return Some(Body::in_pieces(source, u64::MAX));
        }
        let Some(length) = self.value("content-length") else {
            return Some(Body::UntilTheEnd(source));
        };
        Some(Body::Counted { source, left: length.parse().ok()? })
    }

    pub(crate) fn write_to(&self, mut output: impl Write) -> io::Result<()> {
        let mut head = self.first_line.clone();
        for (name, value) in &self.fields {
            head.extend([b"\r\n", name.as_bytes(), b": ", value].concat());
        }
        head.extend(b"\r\n\r\n");
        output.write_all(&head)
    }
}

/// Digits alone: `+5` is five for some, and nothing for others.
fn is_a_length(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit()) && text.parse::<u64>().is_ok()
}

/// What the name of a header is made of (RFC 9110, 5.6.2).
fn is_token(name: &str) -> bool {
    let is_letter = |byte: u8| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte);
    !name.is_empty() && name.bytes().all(is_letter)
}

/// Writes in chunks, or as it comes for those who do not know them.
pub(crate) struct ChunkedWriter<Output> {
    output: Output,
    is_chunked: bool,
}

impl<Output: Write> ChunkedWriter<Output> {
    pub(crate) fn new(output: Output, is_chunked: bool) -> Self {
        Self { output, is_chunked }
    }

    /// Without it, the browser knows that the end is missing.
    pub(crate) fn finish(mut self) -> io::Result<()> {
        if self.is_chunked {
            self.output.write_all(b"0\r\n\r\n")?;
        }
        self.output.flush()
    }
}

impl<Output: Write> Write for ChunkedWriter<Output> {
    fn write(&mut self, piece: &[u8]) -> io::Result<usize> {
        // An empty chunk would end the answer.
        if self.is_chunked && !piece.is_empty() {
            write!(self.output, "{:x}\r\n", piece.len())?;
            self.output.write_all(piece)?;
            self.output.write_all(b"\r\n")?;
        } else {
            self.output.write_all(piece)?;
        }
        Ok(piece.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}
