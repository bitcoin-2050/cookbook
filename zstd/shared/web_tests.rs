//! The tests of `web.rs`, in one recipe of the page.

use std::ffi::OsString;
#[cfg(unix)]
use std::io::{BufRead, BufReader};
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use super::shares::own_share_of;
use super::test_folder::refusal;
use crate::web::{LONGEST_SILENCE, PATIENCE, Refused, Request, Visitor, listen, serve};

fn words(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}

/// A server that gives back the method, the path and the content of each request, on a port of its own.
fn echo() -> String {
    let listener = listen(&words(&["127.0.0.1:0"])).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        serve(&listener, |mut request: Request<'_>| {
            let mut content = format!("{} {} ", request.method, request.path).into_bytes();
            let read = match request.method.as_str() {
                "POST" => request.body(100_000).and_then(|mut file| file.read_to_end(&mut content)),
                _ => Ok(0),
            };
            let refused = read.as_ref().err().and_then(Refused::of);
            let (status, text) = match refused {
                Some(Refused { status, reason }) => (*status, reason.as_bytes()),
                None => ("200 OK", content.as_slice()),
            };
            request.answer(status, &[], text)?;
            Ok("answered".to_owned())
        })
    });
    address
}

fn ask(address: &str, request: &[u8]) -> String {
    try_to_ask(address, request).unwrap()
}

fn try_to_ask(address: &str, request: &[u8]) -> std::io::Result<String> {
    let mut visitor = TcpStream::connect(address)?;
    visitor.write_all(request)?;
    let mut answer = String::new();
    visitor.read_to_string(&mut answer)?;
    Ok(answer)
}

/// Connections opened to say nothing, or half a word.
#[test]
fn passing_a_silent_visitor_makes_nobody_wait() {
    let Some(_) = own_share_of(1) else {
        return; // it was played by a program of its own, with a hundred files open
    };
    let address = echo();
    let mut silent: Vec<TcpStream> =
        (0..50).map(|_| TcpStream::connect(&address).unwrap()).collect();
    silent[0].write_all(b"GET /sl").unwrap();
    let start = Instant::now();
    let answer = ask(&address, b"POST /file?day=1 HTTP/1.1\r\ncontent-length: 5\r\n\r\nhello");
    assert!(answer.ends_with("\r\n\r\nPOST /file hello"), "{answer}");
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// Sixty places, as many people who ask for a file of a gigabyte and take nothing of it, and one more who comes.
#[test]
fn passing_whoever_takes_nothing_gives_their_place() {
    let Some(_) = own_share_of(1) else {
        return; // as above
    };
    let listener = listen(&words(&["127.0.0.1:0"])).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        serve(&listener, |request: Request<'_>| {
            let bytes = if request.path == "/film" { 1 << 30 } else { 5 };
            request.stream("200 OK", &[], bytes, std::io::repeat(b'x'))?;
            Ok("answered".to_owned())
        })
    });
    let ask_for_the_film = |_| {
        let mut visitor = TcpStream::connect(&address).unwrap();
        visitor.write_all(b"GET /film HTTP/1.1\r\n\r\n").unwrap();
        visitor
    };
    let mut idle: Vec<TcpStream> = (0..60).map(ask_for_the_film).collect();
    thread::sleep(Duration::from_millis(500));
    let start = Instant::now();
    for _ in 0..3 {
        assert!(ask(&address, b"GET / HTTP/1.1\r\n\r\n").ends_with("\r\n\r\nxxxxx"));
    }
    assert!(start.elapsed() < Duration::from_secs(5));
    // Whoever takes the film meanwhile keeps their place.
    let mut piece = vec![0; 1 << 20];
    idle[59].read_exact(&mut piece).unwrap();
    for _ in 0..3 {
        ask(&address, b"GET / HTTP/1.1\r\n\r\n");
        idle[59].read_exact(&mut piece).unwrap();
    }
}

/// Stops with the test, however it ends.
#[cfg(unix)]
struct Program(std::process::Child);

#[cfg(unix)]
impl Drop for Program {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// The system gives this server forty files, and seventy visitors say nothing. macOS threw away whoever came next, each time. At its limit, the server
/// takes two files for an instant, to see whether they are left: who asks for one just then has no answer, and asks again, as a browser does.
#[cfg(unix)]
#[test]
fn passing_whoever_speaks_is_answered_when_no_file_is_left() {
    const FEW_FILES: &str = "COOKBOOK_FEW_FILES";
    let own_program = std::env::current_exe().unwrap();
    if std::env::var_os(FEW_FILES).is_some() {
        // This same test, started again below, is the server.
        let listener = listen(&words(&["127.0.0.1:0"])).unwrap();
        writeln!(std::io::stdout(), "address {}", listener.local_addr().unwrap()).unwrap();
        serve(&listener, move |request: Request<'_>| {
            let _what_they_ask = std::fs::File::open(&own_program)?;
            request.answer("200 OK", &[], b"hello")?;
            Ok("answered".to_owned())
        });
    }
    let this_thread = thread::current();
    let mut server = std::process::Command::new("sh");
    server.args(["-c", "ulimit -Sn 40; exec \"$0\" --exact \"$1\""]).arg(&own_program);
    server.arg(this_thread.name().unwrap()).env(FEW_FILES, "yes");
    let mut server = Program(server.stdout(std::process::Stdio::piped()).spawn().unwrap());
    let mut lines = BufReader::new(server.0.stdout.take().unwrap()).lines();
    let address = lines.find_map(|line| {
        line.unwrap().split_once("address ").map(|(_, address)| address.to_owned())
    });
    let address = address.unwrap();

    // Nobody is sent away by then for having said nothing: whoever is answered has the place of somebody.
    let before_the_silent_leave = PATIENCE * 4 / 5;
    let started = Instant::now();
    let _silent: Vec<TcpStream> = (0..70).map(|_| TcpStream::connect(&address).unwrap()).collect();
    let is_answered = |answer: &std::io::Result<String>| {
        answer.as_ref().is_ok_and(|answer| answer.ends_with("\r\n\r\nhello"))
    };
    for _ in 0..5 {
        let mut answer = try_to_ask(&address, b"GET / HTTP/1.1\r\n\r\n");
        while !is_answered(&answer) && started.elapsed() < before_the_silent_leave {
            answer = try_to_ask(&address, b"GET / HTTP/1.1\r\n\r\n");
        }
        assert!(is_answered(&answer), "{answer:?}");
    }
    assert!(started.elapsed() < before_the_silent_leave, "{:?}", started.elapsed());
}

#[test]
fn breaking_another_address_needs_the_option() {
    let error = refusal(listen(&words(&["0.0.0.0:0"])));
    assert!(error.starts_with("0.0.0.0:0: other computers would reach this program"), "{error}");
    listen(&words(&["0.0.0.0:0", "--open-to-the-network"])).unwrap();
    let error = refusal(listen(&words(&["8080"])));
    assert_eq!(error, "8080: an address is written 127.0.0.1:8080");
    let error = refusal(listen(&words(&["127.0.0.1:0", "--open"])));
    assert_eq!(error, "after an address comes --open-to-the-network, or nothing");
}

/// The two ends of a connection: the visitor, and them as the server sees them.
fn a_visitor() -> (TcpStream, Visitor) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let visitor = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    (visitor, Visitor::new(listener.accept().unwrap().0))
}

/// One letter from time to time, for ever: in the request, then in the file that comes with it, whatever the size that it announces.
#[test]
fn breaking_a_visitor_who_is_too_slow_is_let_go() {
    let file = "POST / HTTP/1.1\r\nContent-Length: 20000000\r\n\r\n";
    let in_pieces = "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n1312D00\r\n";
    for beginning in ["", file, in_pieces] {
        let (mut visitor, server_side) = a_visitor();
        visitor.write_all(beginning.as_bytes()).unwrap();
        thread::spawn(move || {
            while visitor.write_all(b"G").is_ok() {
                thread::sleep(Duration::from_millis(20));
            }
        });
        let start = Instant::now();
        let outcome = Request::read(&server_side)
            .and_then(|mut request| request.body(20_000_000)?.read_to_end(&mut Vec::new()));
        let error = outcome.unwrap_err();
        assert!(matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock), "{error}");
        let told = Refused::of(&error).map(|refused| refused.status);
        let expected = if beginning.is_empty() { None } else { Some("408 Request Timeout") };
        assert_eq!(told, expected);
        assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    }
}

/// They take the start of a large file, that their system keeps for them, and nothing more. The place that this start took used to count as
/// much as if they had read it all just now. Some systems take a little more, five and ten seconds later: the silence begins again then, and
/// then alone. What they took is asked of their side, for ours may tell it late.
#[test]
fn breaking_a_visitor_who_takes_a_start_alone_is_let_go_as_soon_as_another() {
    const MARGIN: Duration = Duration::from_secs(2);
    const LONGEST_OF_ALL: Duration = Duration::from_secs(60);
    let (their_side, visitor) = a_visitor();
    their_side.set_nonblocking(true).unwrap();
    let mut kept_by_their_system = vec![0; 20 << 20];
    let file = kept_by_their_system.clone();
    let (sender, outcome) = channel();
    thread::spawn(move || sender.send((&visitor).write_all(&file)));

    let start = Instant::now();
    let (mut taken_bytes, mut last_taken) = (0, start);
    let error = loop {
        if let Ok(outcome) = outcome.recv_timeout(Duration::from_millis(50)) {
            break outcome.unwrap_err();
        }
        let bytes = their_side.peek(&mut kept_by_their_system).unwrap_or(0);
        if bytes > taken_bytes {
            (taken_bytes, last_taken) = (bytes, Instant::now());
        }
        assert!(start.elapsed() < LONGEST_OF_ALL, "still there, {taken_bytes} bytes taken");
    };
    let silence = last_taken.elapsed();
    assert!(matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut), "{error}");
    assert_ne!(taken_bytes, 0);
    assert!(silence < LONGEST_SILENCE + MARGIN, "{silence:?}");
}

const FORTY_THOUSAND: &[u8] = b"POST / HTTP/1.1\r\nContent-Length: 40000\r\n\r\n";

/// The file has come, and our disk is late: it was thrown away, and the visitor was told that they had been too slow.
#[test]
fn neutral_what_we_take_to_work_is_not_their_fault() {
    let (mut visitor, server_side) = a_visitor();
    // More than what the server reads at once.
    visitor.write_all(&[FORTY_THOUSAND, &vec![b'x'; 40_000]].concat()).unwrap();
    let mut request = Request::read(&server_side).unwrap();
    let mut body = request.body(40_000).unwrap();
    let mut half = vec![0; 20_000];
    body.read_exact(&mut half).unwrap();
    thread::sleep(PATIENCE + Duration::from_secs(2));
    body.read_exact(&mut half).unwrap();
    request.answer("200 OK", &[], b"both").unwrap();
    let mut answer = String::new();
    visitor.read_to_string(&mut answer).unwrap();
    assert!(answer.ends_with("\r\n\r\nboth"), "{answer}");
}

/// Twelve seconds for a file, where everybody has ten to begin with: whoever moves is not hurried.
#[test]
fn neutral_a_slow_line_has_the_time_that_it_needs() {
    let (mut visitor, server_side) = a_visitor();
    let sender = thread::spawn(move || {
        visitor.write_all(b"POST / HTTP/1.1\r\nContent-Length: 240000\r\n\r\n").unwrap();
        for _ in 0..12 {
            thread::sleep(Duration::from_secs(1));
            visitor.write_all(&vec![b'x'; 20_000]).unwrap();
        }
    });
    let mut request = Request::read(&server_side).unwrap();
    let count = request.body(240_000).unwrap().read_to_end(&mut Vec::new()).unwrap();
    assert_eq!(count, 240_000);
    sender.join().unwrap();
}

/// `curl` asks before it sends more than a megabyte. Nobody answered, and each large file waited for a second.
#[test]
fn passing_whoever_asks_before_they_send_is_told_to_go_on() {
    let head = "POST /file HTTP/1.1\r\nExpect: 100-Continue\r\nContent-Length: 5\r\n\r\n";
    let mut visitor = TcpStream::connect(echo()).unwrap();
    visitor.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    visitor.write_all(head.as_bytes()).unwrap();
    let mut go_on = [0; 25];
    visitor.read_exact(&mut go_on).unwrap();
    assert_eq!(&go_on, b"HTTP/1.1 100 Continue\r\n\r\n");
    visitor.write_all(b"hello").unwrap();
    let mut answer = String::new();
    visitor.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    assert!(answer.ends_with("\r\n\r\nPOST /file hello"), "{answer}");
}

/// Whoever did not ask, or speaks an older HTTP, and whoever has sent the file already.
#[test]
fn neutral_the_others_hear_one_answer_alone() {
    let address = echo();
    let asks = "Expect: 100-continue\r\n";
    for (version, expect) in [("1.1", ""), ("1.0", asks)] {
        let head = format!("POST /file HTTP/{version}\r\n{expect}Content-Length: 5\r\n\r\n");
        let mut visitor = TcpStream::connect(&address).unwrap();
        visitor.write_all(head.as_bytes()).unwrap();
        visitor.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        let heard = visitor.read(&mut [0; 100]).map_err(|error| error.kind());
        let nothing = [Err(ErrorKind::WouldBlock), Err(ErrorKind::TimedOut)];
        assert!(nothing.contains(&heard), "{version} {expect}: {heard:?}");
    }
    let head = format!("POST /file HTTP/1.1\r\n{asks}Content-Length: 5\r\n\r\n");
    let answer = ask(&address, format!("{head}hello").as_bytes());
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
}

/// A file that we do not take is refused before it is sent.
#[test]
fn breaking_a_file_that_is_refused_is_not_asked_for() {
    let (mut visitor, server_side) = a_visitor();
    let head = "POST / HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 99999999\r\n\r\n";
    visitor.write_all(head.as_bytes()).unwrap();
    visitor.shutdown(Shutdown::Write).unwrap();
    let request = Request::read(&server_side).unwrap();
    request.answer("413 Content Too Large", &[], b"").unwrap();
    let mut answer = String::new();
    visitor.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 413 Content Too Large\r\n"), "{answer}");
}

#[test]
fn neutral_bytes_that_are_not_text_do_not_stop_the_server() {
    let address = echo();
    assert!(ask(&address, b"GET /\xff\xfe HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(ask(&address, b"no colon\r\nhere\r\n\r\n").starts_with("HTTP/1.1 400 Bad Request\r\n"));
    assert!(ask(&address, b"GET /again HTTP/1.1\r\n\r\n").ends_with("GET /again "));
}

/// What a browser opens may come on two lines. And two lengths are none: nobody knows which one is right.
#[test]
fn neutral_a_header_on_two_lines_is_one_list() {
    let (mut visitor, server_side) = a_visitor();
    let headers =
        "Accept-Encoding: gzip\r\nContent-Length: 5\r\naccept-encoding: zstd\r\nContent-Length: 6";
    write!(visitor, "GET / HTTP/1.1\r\n{headers}\r\n\r\n").unwrap();
    let request = Request::read(&server_side).unwrap();
    assert_eq!(request.header("Accept-Encoding"), "gzip, zstd");
    assert_eq!(request.header("content-length"), "5, 6");
}

#[test]
fn inverse_head_gives_the_headers_of_get_alone() {
    let address = echo();
    let answer = ask(&address, b"HEAD /page HTTP/1.1\r\n\r\n");
    assert_eq!(answer, "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n");
}

#[test]
fn derived_a_file_cut_on_the_way_is_an_error() {
    let (mut visitor, server_side) = a_visitor();
    visitor.write_all(b"POST / HTTP/1.1\r\nContent-Length: 8\r\n\r\nhalf").unwrap();
    visitor.shutdown(Shutdown::Write).unwrap();
    let mut request = Request::read(&server_side).unwrap();
    let mut content = Vec::new();
    let error = request.body(8).unwrap().read_to_end(&mut content).unwrap_err();
    assert_eq!((error.kind(), content), (ErrorKind::UnexpectedEof, b"half".to_vec()));
}

/// They were let go without a word, or told that their file had no length when it had two.
#[test]
fn breaking_whoever_is_refused_is_told_why() {
    let address = echo();
    let long = "x".repeat(17_000);
    let wrong_pieces = "the pieces of the file are not as HTTP has them";
    for (request, status, reason) in [
        (
            format!("GET / HTTP/1.1\r\nCookie: {long}\r\n\r\n"),
            "431 Request Header Fields Too Large",
            "the headers are too long",
        ),
        (
            format!("GET /{long} HTTP/1.1\r\n\r\n"),
            "431 Request Header Fields Too Large",
            "the headers are too long",
        ),
        ("GET / HTTP/1.1\r\nCookie\r\n\r\n".into(), "400 Bad Request", "a header has no colon"),
        (
            "POST / HTTP/1.1\r\n\r\n".into(),
            "411 Length Required",
            "the length of the file is missing",
        ),
        (
            "POST / HTTP/1.1\r\nContent-Length: 5\r\ncontent-length: 6\r\n\r\nhello".into(),
            "400 Bad Request",
            "the length of the file is not a number: 5, 6",
        ),
        (
            "POST / HTTP/1.1\r\nContent-Length: +5\r\n\r\nhello".into(),
            "400 Bad Request",
            "the length of the file is not a number: +5",
        ),
        (
            "POST / HTTP/1.1\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n".into(),
            "400 Bad Request",
            "nobody knows where this file ends",
        ),
        (
            "POST / HTTP/1.1\r\nTransfer-Encoding: gzip\r\n\r\n".into(),
            "400 Bad Request",
            "nobody knows where this file ends",
        ),
        (
            "POST / HTTP/1.1\r\nContent-Length: 99999999999999999999\r\n\r\n".into(),
            "413 Content Too Large",
            "send 100000 bytes at most",
        ),
        (
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n186A1\r\n".into(),
            "413 Content Too Large",
            "send 100000 bytes at most",
        ),
        (
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\nhello\r\n".into(),
            "400 Bad Request",
            wrong_pieces,
        ),
        (
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello!\r\n0\r\n\r\n".into(),
            "400 Bad Request",
            wrong_pieces,
        ),
    ] {
        let answer = ask(&address, request.as_bytes());
        let start: String = request.chars().take(80).collect();
        assert!(answer.starts_with(&format!("HTTP/1.1 {status}\r\n")), "{start}: {answer}");
        assert_eq!(answer.split("\r\n\r\n").nth(1).unwrap().trim_end(), reason, "{start}");
    }
}

/// Refused at the first line, with eight megabytes still on their way: closed on them, the connection would be cut, and the reason lost.
#[test]
fn breaking_whoever_is_refused_while_they_send_still_reads_why() {
    let request = [&b"POST / HTTP/1.1\r\nCookie\r\n\r\n"[..], &vec![b'x'; 8 << 20]].concat();
    let answer = ask(&echo(), &request);
    assert!(answer.ends_with("\r\n\r\na header has no colon\n"), "{answer}");
}

/// A file cut on its way was a fault of the server, `500`. Cut at any byte, it is never taken for a shorter one.
#[test]
fn breaking_a_file_cut_anywhere_is_told_and_never_taken() {
    let address = echo();
    let counted = "POST /file HTTP/1.1\r\nContent-Length: 11\r\n\r\nhello again";
    let in_pieces = "POST /file HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6; x=y\r\n again\r\n0\r\nLast: one\r\n\r\n";
    for whole in [counted, in_pieces] {
        let answer = ask(&address, whole.as_bytes());
        assert!(answer.ends_with("\r\n\r\nPOST /file hello again"), "{answer}");
        let file_start = whole.find("\r\n\r\n").unwrap() + 4;
        for end in 0..whole.len() {
            let mut visitor = TcpStream::connect(&address).unwrap();
            visitor.write_all(&whole.as_bytes()[..end]).unwrap();
            visitor.shutdown(Shutdown::Write).unwrap();
            let mut answer = String::new();
            visitor.read_to_string(&mut answer).unwrap();
            if end < file_start {
                assert_eq!(answer, "", "{end}"); // whoever left before the file asked for nothing
            } else {
                assert!(answer.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{end}: {answer}");
                assert!(answer.ends_with("the end of the file did not come"), "{end}: {answer}");
            }
        }
    }
}
