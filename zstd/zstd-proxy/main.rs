//! Stands in front of the web server that you have, whatever its language, and compresses its answers for the browsers that open
//! zstd. Nothing changes in the server.
//!
//! `zstd-proxy <address for the browsers> <address of your server>`, such as `127.0.0.1:8080 127.0.0.1:8000`.

use std::io::{self, BufRead, BufReader, BufWriter, ErrorKind, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use bitcoin2050_zstd::stream::write::Encoder;
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};

#[path = "../shared/accept.rs"]
mod accept;
#[path = "../shared/command.rs"]
mod command;
mod http;
mod sent;
#[path = "../shared/web.rs"]
mod web;

use accept::accepts_zstd;
use command::{run, say};
use http::{ChunkedWriter, Head};
use sent::Sent;
use web::{LONGEST_SILENCE, Visitor, listen, welcome};

/// Two megabytes and a half each. One more, and the browser that moved nothing for the longest time gives its place.
const MOST_BROWSERS: usize = 500;
/// Under it, the answer goes in one packet anyway.
const SMALLEST_ANSWER_BYTES: u64 = 500;
const PIECE_BYTES: usize = 64 * 1024;
/// 2 to the power of 19, 512 KB: how far back a page finds what it repeats. Few pages are longer, and each browser costs that much.
const WINDOW_LOG: u32 = 19;

const USAGE: &str = "usage: zstd-proxy <address for the browsers> <address of your server>";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let [address, server, option @ ..] = arguments else {
            return Err(USAGE.into());
        };
        let server = server.to_string_lossy();
        let server = server
            .parse()
            .map_err(|_| format!("{server}: the address of your server is like 127.0.0.1:8000"))?;
        let listener = listen(&[std::slice::from_ref(address), option].concat())?;
        say(format!("http://{}/, in front of {server}", listener.local_addr()?));
        welcome(&listener, MOST_BROWSERS, move |browser| {
            // A browser that leaves in the middle of a page is no failure.
            let _ = serve(browser, server);
            browser.send_away();
        })
    })
}

/// What the browser asked for, as far as the answer depends on it.
struct Wants {
    /// It opens zstd, and what it asks for is not compressed already: an `export.json.zst` goes out as it is.
    opens_zstd: bool,
    /// `HEAD`: the headers alone.
    has_body: bool,
    /// HTTP/1.0, which the servers in front of us may speak, knows no answer in chunks.
    knows_chunks: bool,
}

impl Wants {
    fn of(request: &Head) -> Self {
        const PACKED: [&str; 8] = [".zst", ".gz", ".br", ".bz2", ".xz", ".lz4", ".zip", ".7z"];
        let line = String::from_utf8_lossy(&request.first_line).to_ascii_lowercase();
        let path = line.split([' ', '?']).nth(1).unwrap_or_default();
        let is_packed = PACKED.iter().any(|ending| path.ends_with(ending));
        let accepts = request.value("accept-encoding").is_some_and(|value| accepts_zstd(&value));
        Self {
            opens_zstd: accepts && !is_packed,
            has_body: !line.starts_with("head "),
            knows_chunks: !line.ends_with("http/1.0"),
        }
    }
}

/// Whether the browser wants to leave HTTP, for a chat or a game.
fn asks_for_a_websocket(request: &Head) -> bool {
    request.has_word("connection", "upgrade") && request.has_word("upgrade", "websocket")
}

fn serve(browser: &Visitor, server: SocketAddr) -> io::Result<()> {
    let mut from_browser = BufReader::new(browser);
    let mut request = match Head::read(&mut from_browser) {
        Ok(Some(request)) if request.is_a_clear_request() => request,
        Ok(Some(_)) => {
            return browser.refuse("400 Bad Request", "this request can be read in two ways");
        }
        Ok(None) => return Ok(()), // opened in advance, and not used
        Err(error) => return browser.refuse_because_of(error).map(drop),
    };
    let wants = Wants::of(&request);
    if wants.opens_zstd {
        // What the server compresses itself would come as noise.
        request.set("Accept-Encoding", "identity");
    }
    let is_websocket = asks_for_a_websocket(&request);
    if is_websocket {
        request.set("Connection", "Upgrade");
    } else {
        // One request, one answer. A server that changed to HTTP/2 here would read requests that we have not seen.
        request.remove("Upgrade");
        request.set("Connection", "close");
    }
    say_who_asks(&mut request, browser.connection.peer_addr()?.ip());

    let sent = if request.has_a_body() {
        match Sent::with(&mut request, &mut from_browser) {
            Ok(sent) => Some(sent),
            Err(error) => return browser.refuse_because_of(error).map(drop),
        }
    } else {
        None
    };

    let Ok(to_server) = TcpStream::connect(server) else {
        return say_that_the_server_is_away(browser);
    };
    if request.write_to(&to_server).is_err() {
        return say_that_the_server_is_away(browser);
    }
    let (agrees, agreement) = channel();
    let agrees = is_websocket.then_some(agrees);
    thread::scope(|scope| {
        let listen = || {
            let agreement = agreement; // one thread alone waits for it
            let _ = hear(sent, &from_browser, &to_server, &agreement);
            let _ = to_server.shutdown(Shutdown::Write);
        };
        thread::Builder::new().spawn_scoped(scope, listen)?;
        let answered = answer(&to_server, browser, &wants, agrees);
        // Ends `hear`, which waits for a browser that has nothing more to say.
        browser.send_away();
        let _ = to_server.shutdown(Shutdown::Both);
        answered
    })
}

/// It is not there, it fell before it said anything, or what it says is no HTTP. The visitor is told, and not left before an empty page.
fn say_that_the_server_is_away(browser: &Visitor) -> io::Result<()> {
    browser.refuse("502 Bad Gateway", "the server behind this one gives no answer")
}

/// Nginx or Caddy, on this computer, write the address of the visitor. Whoever comes from another computer may have invented it.
fn say_who_asks(request: &mut Head, caller: IpAddr) {
    let is_from_here = caller.to_canonical().is_loopback();
    // For many servers, `X_Forwarded_For` is the same name, and neither Nginx nor Caddy writes it.
    request.remove_if(|name| says_who_asks(name) && (!is_from_here || name.contains('_')));
    if request.value("x-forwarded-for").is_none() {
        request.add("X-Forwarded-For", &caller.to_canonical().to_string());
    }
}

/// Whatever the server or the network in front of it calls the address of the visitor, or the way that they came.
fn says_who_asks(name: &str) -> bool {
    const NAMES: [&str; 7] = [
        "forwarded",
        "x-real-ip",
        "x-client-ip",
        "x-cluster-client-ip",
        "true-client-ip",
        "cf-connecting-ip",
        "fastly-client-ip",
    ];
    let name = name.to_ascii_lowercase().replace('_', "-");
    name.starts_with("x-forwarded-") || NAMES.contains(&name.as_str())
}

/// Passes on what came with the request, then the side of the browser in a conversation, that may be silent for hours.
fn hear(
    sent: Option<Sent>,
    from_browser: &BufReader<&Visitor>,
    to_server: &TcpStream,
    agreement: &Receiver<()>,
) -> io::Result<()> {
    if let Some(sent) = sent {
        sent.give_to(to_server)?;
    }
    let browser = *from_browser.get_ref();
    browser.connection.set_read_timeout(None).ok();
    let mut has_agreed = false;
    let already_read = from_browser.buffer().to_vec();
    let rest = already_read.chain(&browser.connection);
    pass_on(rest, browser, |piece| {
        // After its request, a browser has nothing to say, unless the server agrees to a conversation. A second request, hidden behind the
        // first one, would reach the server with whatever address it likes.
        if !has_agreed {
            agreement.recv().map_err(|_| ErrorKind::InvalidData)?;
            has_agreed = true;
        }
        Write::write_all(&mut { to_server }, piece)
    })
}

fn answer(
    from_server: impl Read,
    browser: &Visitor,
    wants: &Wants,
    agrees: Option<Sender<()>>,
) -> io::Result<()> {
    let mut from_server = BufReader::with_capacity(PIECE_BYTES, from_server);
    let Ok(mut head) = read_answer(&mut from_server) else {
        return say_that_the_server_is_away(browser);
    };
    while head.status() / 100 == 1 && head.status() != 101 {
        // "Wait, I am at work": the true answer comes after.
        head.write_to(browser)?;
        let Ok(next) = read_answer(&mut from_server) else {
            return say_that_the_server_is_away(browser);
        };
        head = next;
    }
    if head.status() != 101 {
        head.speak_http_1_1();
        head.set("Connection", "close");
    } else if let Some(agrees) = agrees {
        agrees.send(()).ok(); // it fails when the browser has left
    } else {
        return say_that_the_server_is_away(browser); // nobody asked for this conversation
    }
    if is_worth_compressing(&head) {
        head.add("Vary", "Accept-Encoding");
        if wants.opens_zstd {
            return compress_answer(head, from_server, browser, wants);
        }
    }
    browser.give_time(LONGEST_SILENCE);
    head.write_to(browser)?;
    pass_on(from_server, browser, |piece| Write::write_all(&mut &*browser, piece))
}

fn read_answer(from_server: &mut impl BufRead) -> io::Result<Head> {
    let head = Head::read(from_server)?.ok_or(ErrorKind::UnexpectedEof)?;
    let is_http = head.first_line.starts_with(b"HTTP/1.") && head.status() >= 100;
    let has_an_end = head.body(io::empty()).is_some();
    if is_http && has_an_end { Ok(head) } else { Err(ErrorKind::InvalidData.into()) }
}

/// Gives each piece to `write` as soon as it comes. The browser has a minute for each: one that moves nothing any more is let go.
fn pass_on(
    mut source: impl Read,
    browser: &Visitor,
    mut write: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let count = source.read(&mut piece)?;
        let Some(read) = piece.get(..count).filter(|read| !read.is_empty()) else {
            return Ok(());
        };
        browser.give_time(LONGEST_SILENCE);
        write(read)?;
    }
}

/// A text that nobody compressed yet, and that may be changed on its way.
fn is_worth_compressing(head: &Head) -> bool {
    let is_whole = !matches!(head.status(), 101 | 204 | 206 | 304);
    let is_as_it_is = head.value("content-encoding").is_none()
        && head.value("transfer-encoding").is_none_or(|name| name.eq_ignore_ascii_case("chunked"));
    let may_change = !head
        .value("cache-control")
        .is_some_and(|value| value.to_ascii_lowercase().contains("no-transform"));
    let is_large = head
        .value("content-length")
        .is_none_or(|bytes| bytes.parse().is_ok_and(|bytes: u64| bytes >= SMALLEST_ANSWER_BYTES));
    let is_text = head.value("content-type").is_some_and(|value| is_text(&value));
    is_whole && is_as_it_is && may_change && is_large && is_text
}

/// `image/svg+xml` is one, and `application/vnd.openxmlformats-officedocument.spreadsheetml.sheet` is not: a table of Excel is compressed
/// already.
fn is_text(content_type: &str) -> bool {
    const WORDS: [&str; 7] = ["json", "ndjson", "javascript", "xml", "wasm", "ttf", "yaml"];
    let kind = content_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    kind.starts_with("text/") || kind.split(['/', '+', '.', '-']).any(|word| WORDS.contains(&word))
}

fn compress_answer(
    mut head: Head,
    from_server: impl BufRead,
    browser: &Visitor,
    wants: &Wants,
) -> io::Result<()> {
    let body = head.body(from_server).ok_or(ErrorKind::InvalidData)?;
    head.remove("content-length");
    head.remove("transfer-encoding");
    head.remove("accept-ranges");
    head.set("Content-Encoding", "zstd");
    if let Some(tag) = head.value("etag").filter(|tag| !tag.starts_with("W/")) {
        head.set("ETag", &format!("W/{tag}")); // the same page, and not the same bytes
    }
    if wants.knows_chunks {
        head.set("Transfer-Encoding", "chunked");
    }
    browser.give_time(LONGEST_SILENCE);
    head.write_to(browser)?;
    if !wants.has_body {
        return Ok(());
    }

    let output = ChunkedWriter::new(BufWriter::new(browser), wants.knows_chunks);
    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    let window = CompressionParameter::WindowLog(Some(WINDOW_LOG));
    parameters.set(window).map_err(io::Error::other)?;
    let mut encoder = Encoder::with_parameters(output, &parameters);
    // An error here, a server that stops half way, leaves the answer without its end: the browser knows it.
    pass_on(body, browser, |piece| {
        encoder.write_all(piece)?;
        encoder.flush() // a page that comes in pieces is shown in pieces
    })?;
    encoder.finish()?.finish()
}

#[cfg(test)]
mod tests;
