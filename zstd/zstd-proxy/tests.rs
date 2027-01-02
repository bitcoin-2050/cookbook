use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use bitcoin2050_zstd::stream::read::Decoder;
use bitcoin2050_zstd::{DecoderLimits, decompress};

use super::*;
use sent::{MOST_WAITING_BYTES, WAITING_BYTES};
use shares::own_share_of;
use web::{Body, PATIENCE, Request};

#[path = "../shared/shares.rs"]
mod shares;

const BROWSER: &str = "gzip, deflate, br, zstd";

fn page() -> Vec<u8> {
    format!("<ul>{}</ul>", "<li>one more line of the page</li>".repeat(500)).into_bytes()
}

fn with_length(content_type: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nETag: \"v1\"\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

/// A server that gives one answer, and says what it was asked. Then the proxy in front of it, for one browser.
fn in_front_of(answer: Vec<u8>) -> (SocketAddr, Receiver<Vec<u8>>) {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let server_address = server.local_addr().unwrap();
    let (asked, questions) = channel();
    thread::spawn(move || {
        let (mut connection, _) = server.accept().unwrap();
        asked.send(question_on(&mut connection)).unwrap();
        let _ = connection.write_all(&answer);
    });
    (proxy_of(server_address), questions)
}

/// All that the proxy says. It may be late in the middle, and once it has said everything, it stays there and waits.
fn question_on(connection: &mut TcpStream) -> Vec<u8> {
    let (mut question, mut piece) = (Vec::new(), vec![0; 64 * 1024]);
    connection.set_read_timeout(Some(PATIENCE)).unwrap();
    while !is_whole(&question) {
        match connection.read(&mut piece) {
            Ok(count @ 1..) => question.extend_from_slice(&piece[..count]),
            _ => return question,
        }
    }
    // What nobody announced would come right behind.
    connection.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    let _ = connection.read_to_end(&mut question);
    question
}

/// The headers, and as many bytes as they announce.
fn is_whole(question: &[u8]) -> bool {
    let Some(end) = question.windows(4).position(|bytes| bytes == b"\r\n\r\n") else {
        return false;
    };
    let headers = String::from_utf8_lossy(&question[..end]).to_ascii_lowercase();
    let length = headers.lines().find_map(|line| line.strip_prefix("content-length:"));
    let length: usize = length.map_or(0, |length| length.trim().parse().unwrap());
    question.len() >= end + 4 + length
}

fn proxy_of(server: SocketAddr) -> SocketAddr {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (browser, _) = listener.accept().unwrap();
        let _ = serve(&Visitor::new(browser), server);
    });
    address
}

/// The headers in small letters and the body, as they came.
fn ask(proxy: SocketAddr, request: &str) -> (String, Vec<u8>) {
    let mut browser = TcpStream::connect(proxy).unwrap();
    browser.write_all(request.as_bytes()).unwrap();
    let mut answered = Vec::new();
    browser.read_to_end(&mut answered).unwrap();
    let end = answered.windows(4).position(|bytes| bytes == b"\r\n\r\n").unwrap() + 4;
    let head = String::from_utf8(answered[..end].to_vec()).unwrap().to_ascii_lowercase();
    (head, answered[end..].to_vec())
}

fn get(accept_encoding: &str) -> String {
    format!("GET / HTTP/1.1\r\nHost: shop\r\nAccept-Encoding: {accept_encoding}\r\n\r\n")
}

fn out_of_chunks(body: &[u8]) -> io::Result<Vec<u8>> {
    let mut whole = Vec::new();
    Body::in_pieces(body, u64::MAX).read_to_end(&mut whole)?;
    Ok(whole)
}

fn opened(packed: &[u8]) -> Vec<u8> {
    decompress(packed, &DecoderLimits::for_output(1 << 20), None).unwrap()
}

#[test]
fn passing_a_page_is_compressed_on_its_way() {
    let (proxy, questions) = in_front_of(with_length("text/html; charset=utf-8", &page()));
    let (head, body) = ask(proxy, &get(BROWSER));
    for header in ["content-encoding: zstd", "vary: accept-encoding", "etag: w/\"v1\""] {
        assert!(head.contains(&format!("\r\n{header}\r\n")), "{header} in {head}");
    }
    assert!(!head.contains("content-length"), "{head}");
    assert!(body.len() < page().len() / 40, "{}", body.len());
    assert_eq!(opened(&out_of_chunks(&body).unwrap()), page());

    let question = String::from_utf8(questions.recv().unwrap()).unwrap();
    for header in ["Host: shop", "Accept-Encoding: identity", "X-Forwarded-For: 127.0.0.1"] {
        assert!(question.contains(&format!("\r\n{header}\r\n")), "{header} in {question}");
    }
}

/// `python3 -m http.server` speaks HTTP/1.0. Chunks under that name are noise for Chrome, which shows an empty page.
#[test]
fn passing_the_page_of_an_old_server_is_told_in_our_own_http() {
    let answer = [b"HTTP/1.0 200 OK\r\n", &with_length("text/html", &page())[17..]].concat();
    let (proxy, _questions) = in_front_of(answer.clone());
    let (head, body) = ask(proxy, &get(BROWSER));
    assert!(head.starts_with("http/1.1 200 ok\r\n"), "{head}");
    assert!(head.contains("\r\ntransfer-encoding: chunked\r\n"), "{head}");
    assert_eq!(opened(&out_of_chunks(&body).unwrap()), page());

    let (proxy, _questions) = in_front_of(answer);
    let (head, body) = ask(proxy, &get("gzip"));
    assert!(head.starts_with("http/1.1 200 ok\r\n"), "{head}");
    assert_eq!(body, page());
}

/// Servers that make a page as they go do not know its length.
#[test]
fn passing_an_answer_in_chunks_is_read_whatever_their_size() {
    let mut answer = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
        Transfer-Encoding: chunked\r\n\r\n"
        .to_vec();
    for chunk in page().chunks(701) {
        answer.extend(format!("{:X};name=value\r\n", chunk.len()).bytes());
        answer.extend([chunk, b"\r\n"].concat());
    }
    answer.extend(b"0\r\nServer-Timing: 12\r\n\r\n");
    let (proxy, _questions) = in_front_of(answer);
    let (_, body) = ask(proxy, &get(BROWSER));
    assert_eq!(opened(&out_of_chunks(&body).unwrap()), page());
}

/// One letter from time to time, for ever: with a delay for each letter, a thousand of them would close the site.
#[test]
fn breaking_a_browser_that_never_ends_its_request_is_let_go() {
    let proxy = proxy_of((Ipv4Addr::LOCALHOST, 9).into());
    let mut browser = TcpStream::connect(proxy).unwrap();
    let start = Instant::now();
    browser.write_all(b"GET / HTTP/1.1\r\nCookie: ").unwrap();
    while browser.write_all(b"a").is_ok() {
        thread::sleep(Duration::from_millis(500));
        assert!(start.elapsed() < PATIENCE * 2, "it is still there");
    }
    assert!(start.elapsed() >= PATIENCE / 2);
}

/// They ask for a film of text and take nothing of it: each held two threads and four megabytes, for ever.
#[test]
fn breaking_a_browser_that_takes_nothing_is_let_go() {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let proxy = proxy_of(server.local_addr().unwrap());
    let mut browser = TcpStream::connect(proxy).unwrap();
    browser.write_all(b"GET / HTTP/1.1\r\nAccept-Encoding: gzip\r\n\r\n").unwrap();
    let (mut connection, _) = server.accept().unwrap();
    connection.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\n").unwrap();
    let start = Instant::now();
    while connection.write_all(&vec![b'x'; 100_000]).is_ok() {
        assert!(start.elapsed() < PATIENCE * 3, "it is still there");
    }
}

/// Half of a form, then nothing, or the end of the line: with the headers that announced a whole one, a server took the half for all of it.
#[test]
fn breaking_a_file_that_stops_half_way_never_reaches_the_server() {
    let counted = "POST / HTTP/1.1\r\nContent-Length: 100\r\n\r\nname=";
    let in_pieces = "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nname=\r\n";
    for (request, leaves, status) in [
        (counted, true, "400 Bad Request"),
        (in_pieces, true, "400 Bad Request"),
        (counted, false, "408 Request Timeout"),
    ] {
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut browser = TcpStream::connect(proxy_of(server.local_addr().unwrap())).unwrap();
        browser.write_all(request.as_bytes()).unwrap();
        if leaves {
            browser.shutdown(Shutdown::Write).unwrap();
        }
        let mut answered = String::new();
        browser.read_to_string(&mut answered).unwrap();
        assert!(answered.starts_with(&format!("HTTP/1.1 {status}\r\n")), "{answered}");
        server.set_nonblocking(true).unwrap();
        assert_eq!(server.accept().unwrap_err().kind(), ErrorKind::WouldBlock, "{request}");
    }
}

/// The proxy counts what it took, or gave, a moment after the line has carried it: on a busy computer, a long moment.
fn until_so_many_bytes_wait(count: usize) {
    let started = Instant::now();
    let waiting = || WAITING_BYTES.load(Ordering::Relaxed);
    while waiting() != count as u64 {
        assert!(started.elapsed() < PATIENCE, "{} bytes wait, and not {count}", waiting());
        thread::sleep(Duration::from_millis(5));
    }
}

/// What waits on the disk has a limit, for all the browsers together, and there is room again once a file has gone on.
#[test]
fn breaking_too_many_files_at_once_are_told_to_come_back() {
    let Some(_) = own_share_of(1) else {
        return; // it was played by a program of its own: the files of the other tests count too
    };
    let half = usize::try_from(MOST_WAITING_BYTES / 2).unwrap() + 1;
    let request = [
        format!("POST / HTTP/1.1\r\nContent-Length: {half}\r\n\r\n").as_bytes(),
        &vec![b'x'; half],
    ]
    .concat();
    for _ in 0..2 {
        until_so_many_bytes_wait(0);
        let (proxy, questions) = in_front_of(with_length("text/plain", b"thank you"));
        let nobody = proxy_of((Ipv4Addr::LOCALHOST, 9).into());
        // The first one has not said its last byte.
        let mut first = TcpStream::connect(proxy).unwrap();
        first.write_all(&request[..request.len() - 1]).unwrap();
        until_so_many_bytes_wait(half - 1);
        let mut second = TcpStream::connect(nobody).unwrap();
        second.write_all(&request).unwrap();
        let mut answered = String::new();
        second.read_to_string(&mut answered).unwrap();
        assert!(answered.starts_with("HTTP/1.1 503 Service Unavailable\r\n"), "{answered}");
        let reason = "\r\n\r\ntoo many files are on their way, come back later\n";
        assert!(answered.ends_with(reason), "{answered}");

        until_so_many_bytes_wait(half - 1);
        first.write_all(b"x").unwrap();
        answered.clear();
        first.read_to_string(&mut answered).unwrap();
        assert!(answered.ends_with("\r\n\r\nthank you"), "{answered}");
        let question = questions.recv().unwrap();
        assert!(question.ends_with(&vec![b'x'; half]) && question.len() < half + 200);
    }
}

/// The disk is full, or the folder of the files that come and go is not there.
#[cfg(unix)]
#[test]
fn breaking_a_disk_that_takes_nothing_is_told() {
    const NO_DISK: &str = "COOKBOOK_NO_DISK";
    if std::env::var_os(NO_DISK).is_none() {
        // The same test, in a program of its own that has no such folder.
        let mut program = std::process::Command::new(std::env::current_exe().unwrap());
        let own_name = thread::current().name().unwrap().to_owned();
        program.args([own_name.as_str(), "--exact"]).env(NO_DISK, "yes");
        let ended = program.env("TMPDIR", "/no/such/folder").output().unwrap();
        let said = String::from_utf8_lossy(&ended.stdout);
        assert!(ended.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let nobody = (Ipv4Addr::LOCALHOST, 9).into();
    let request = "POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello";
    let (head, body) = ask(proxy_of(nobody), request);
    assert!(head.starts_with("http/1.1 500 internal server error\r\n"), "{head}");
    assert_eq!(body, b"this server cannot take a file now, come back later\n");
}

/// `curl` asks before it sends a large file. We take it, so we answer, and the server has nothing more to say about it.
#[test]
fn passing_whoever_asks_before_they_send_is_told_to_go_on() {
    let (proxy, questions) = in_front_of(with_length("text/plain", b"thank you"));
    let mut browser = TcpStream::connect(proxy).unwrap();
    let head = "POST / HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 5\r\n\r\n";
    browser.write_all(head.as_bytes()).unwrap();
    let mut go_on = [0; 25];
    browser.read_exact(&mut go_on).unwrap();
    assert_eq!(&go_on, b"HTTP/1.1 100 Continue\r\n\r\n");
    browser.write_all(b"hello").unwrap();
    let mut answered = String::new();
    browser.read_to_string(&mut answered).unwrap();
    assert!(answered.starts_with("HTTP/1.1 200 OK\r\n"), "{answered}");
    let question = String::from_utf8(questions.recv().unwrap()).unwrap();
    assert!(question.ends_with("\r\n\r\nhello") && !question.contains("Expect"), "{question}");
}

/// Past 64 KB of headers, or for one without a colon, the line was closed without a word.
#[test]
fn breaking_a_request_that_makes_no_sense_is_refused_with_the_reason() {
    let long = format!("GET / HTTP/1.1\r\nCookie: {}\r\n\r\n", "x".repeat(70_000));
    let no_colon = "GET / HTTP/1.1\r\nCookie\r\n\r\n";
    for (request, status, reason) in [
        (long.as_str(), "431 request header fields too large", "the headers are too long"),
        (no_colon, "400 bad request", "a header has no name, or no colon"),
        ("GET / HTTP/3\r\n\r\n", "400 bad request", "this request can be read in two ways"),
    ] {
        let (head, body) = ask(proxy_of((Ipv4Addr::LOCALHOST, 9).into()), request);
        assert!(head.starts_with(&format!("http/1.1 {status}\r\n")), "{head}");
        assert_eq!(body, format!("{reason}\n").into_bytes());
    }
}

/// Whoever comes straight from the network writes what they like in these headers.
#[test]
fn breaking_nobody_chooses_the_address_that_the_server_sees() {
    let seen = |caller: &str| {
        let request = "GET / HTTP/1.1\r\nX-Real-IP: 198.51.100.1\r\nForwarded: for=198.51.100.1\r\n\
            x-forwarded-for: 198.51.100.1\r\n\r\n";
        let mut request = Head::read(&mut request.as_bytes()).unwrap().unwrap();
        say_who_asks(&mut request, caller.parse().unwrap());
        ["X-Forwarded-For", "X-Real-IP", "Forwarded"].map(|name| request.value(name))
    };
    assert_eq!(seen("203.0.113.9"), [Some("203.0.113.9".to_owned()), None, None]);
    // Nginx or Caddy, on this computer: they know who it is.
    let address = Some("198.51.100.1".to_owned());
    let kept = [address.clone(), address, Some("for=198.51.100.1".to_owned())];
    for ours in ["127.0.0.1", "::1", "::ffff:127.0.0.1"] {
        assert_eq!(seen(ours), kept, "{ours}");
    }
}

/// Python, Ruby and PHP read `X_Forwarded_For` as the same name. Caddy passes it on, and writes its own beside it.
#[test]
fn breaking_the_address_has_no_second_name() {
    let left = |caller: &str| {
        let request = "GET / HTTP/1.1\r\nX_Forwarded_For: 10.0.0.1\r\nx_real-ip: 10.0.0.1\r\n\
            X-Forwarded-Host: bank\r\nCF-Connecting-IP: 10.0.0.1\r\nX-Shop_Key: 7\r\n\r\n";
        let mut request = Head::read(&mut request.as_bytes()).unwrap().unwrap();
        say_who_asks(&mut request, caller.parse().unwrap());
        let mut head = Vec::new();
        request.write_to(&mut head).unwrap();
        let head = String::from_utf8(head).unwrap();
        head.trim_end().lines().skip(1).map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(left("203.0.113.9"), ["X-Shop_Key: 7", "X-Forwarded-For: 203.0.113.9"]);
    let from_caddy = ["X-Forwarded-Host: bank", "CF-Connecting-IP: 10.0.0.1", "X-Shop_Key: 7"];
    assert_eq!(left("127.0.0.1")[..3], from_caddy);
}

/// A server that keeps the line open after its answer, as most do. Gives all that it heard.
fn heard_by_a_patient_server(request: &str, answer: &'static [u8]) -> String {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let proxy = proxy_of(server.local_addr().unwrap());
    let mut browser = TcpStream::connect(proxy).unwrap();
    browser.write_all(request.as_bytes()).unwrap();
    let (mut connection, _) = server.accept().unwrap();
    let mut heard = question_on(&mut connection);
    connection.write_all(answer).unwrap();
    connection.set_read_timeout(Some(PATIENCE)).unwrap(); // until the proxy leaves
    let _ = connection.read_to_end(&mut heard);
    String::from_utf8(heard).unwrap()
}

/// The proxy has written the address of the visitor in the first request. A second one, hidden behind it, went through with another.
#[test]
fn breaking_a_second_request_never_reaches_the_server() {
    let forged = "GET /forged HTTP/1.1\r\nHost: shop\r\nX-Forwarded-For: 10.0.0.1\r\n\r\n";
    for (first, body) in [
        ("GET / HTTP/1.1\r\nUpgrade: x\r\nConnection: keep-alive\r\n\r\n", ""),
        ("GET / HTTP/1.1\r\nUpgrade: h2c\r\nConnection: Upgrade\r\n\r\n", ""),
        ("GET / HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n", ""),
        ("POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\n", "hello"),
        ("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", "5\r\nhello\r\n0\r\n\r\n"),
    ] {
        let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
        let heard = heard_by_a_patient_server(&format!("{first}{body}{forged}"), answer);
        let file = if body.is_empty() { "" } else { "hello" };
        assert!(heard.ends_with(&format!("\r\n\r\n{file}")), "{heard}");
        assert!(!heard.contains("forged"), "{heard}");
    }
}

/// A server that knows HTTP/2 offers to go on in it. The requests that follow would have the addresses that the visitor writes.
#[test]
fn breaking_a_change_to_http_2_is_never_asked_of_the_server() {
    let request =
        "GET / HTTP/1.1\r\nUpgrade: h2c\r\nConnection: Upgrade, HTTP2-Settings\r\n\r\nPRI *";
    let agrees = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: h2c\r\nConnection: Upgrade\r\n\r\n";
    let heard = heard_by_a_patient_server(request, agrees);
    assert!(!heard.contains("h2c") && !heard.contains("PRI"), "{heard}");
    assert!(heard.contains("\r\nConnection: close\r\n"), "{heard}");
}

/// With a space before the colon, or a line cut by a lonely return, the header is one thing for us and another one for the server.
#[test]
fn breaking_a_request_that_can_be_read_in_two_ways_is_refused() {
    let nobody = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap();
    let answer_to = |request: &str| ask(proxy_of(nobody), request).0;
    for lines in [
        "X-Forwarded-For : 10.0.0.1",
        "Cookie: a\rX-Forwarded-For: 10.0.0.1",
        "Cookie: a\r\n X-Forwarded-For: 10.0.0.1",
        "no colon",
        "Host: shop\r\nHost: bank",
        "Content-Length: 5\r\nContent-Length: 6",
        "Content-Length: +5",
        "Content-Length:",
        "Content-Length: 99999999999999999999",
        "Content-Length: 5\r\nTransfer-Encoding: chunked",
        "Transfer-Encoding: gzip, chunked",
    ] {
        let refused = answer_to(&format!("POST / HTTP/1.1\r\n{lines}\r\n\r\nhello"));
        assert!(refused.starts_with("http/1.1 400 "), "{lines}: {refused}");
    }
    let old_with_chunks = "POST / HTTP/1.0\r\nTransfer-Encoding: chunked";
    for start in ["GET /", "GET / HTTP/2.0", "GET /a b HTTP/1.1", old_with_chunks] {
        let refused = answer_to(&format!("{start}\r\n\r\n"));
        assert!(refused.starts_with("http/1.1 400 "), "{start}: {refused}");
    }
    // This one is clear, and it is the server that is away.
    let clear = answer_to("GET /a%20b HTTP/1.0\r\nCookie: a\tb\r\nhost: shop\r\n\r\n");
    assert!(clear.starts_with("http/1.1 502 "), "{clear}");
}

/// The code of the page, under "In a server of yours", letter for letter.
fn the_code_of_the_page(listener: &TcpListener) -> io::Result<()> {
    let visitor = Visitor::new(listener.accept()?.0);
    let request = Request::read(&visitor)?;
    println!("{} {}", request.method, request.path);

    let headers = "Content-Type: text/csv\r\nContent-Encoding: zstd\r\nTransfer-Encoding: chunked\r\nConnection: close";
    write!(&visitor, "HTTP/1.1 200 OK\r\n{headers}\r\n\r\n")?;

    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    parameters.set(CompressionParameter::WindowLog(Some(WINDOW_LOG))).map_err(io::Error::other)?;
    let output = ChunkedWriter::new(BufWriter::new(&visitor), true);
    let mut encoder = Encoder::with_parameters(output, &parameters);
    for row in 1..=1_000 {
        writeln!(encoder, "{row},Lyon,4990")?;
        encoder.flush()?;
    }
    encoder.finish()?.finish()?;
    visitor.end()?;
    Ok(())
}

/// It closed the connection on a request that it had never read: one answer out of two lost its end.
#[test]
fn derived_the_code_of_the_page_gives_the_whole_answer_each_time() {
    let ours = include_str!("tests.rs").replace("\r\n", "\n");
    let from = ours.find("    let visitor = Visitor::new(listener.accept()?.0);").unwrap();
    let to = ours.find("    Ok(())\n}\n\n/// It closed").unwrap();
    let code = ours[from..to].lines().map(|line| line.strip_prefix("    ").unwrap_or(line));
    let code = code.collect::<Vec<&str>>().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&code), "the page has another code than this test");

    let rows: String = (1..=1_000).map(|row| format!("{row},Lyon,4990\n")).collect();
    let more_headers = "User-Agent: a browser\r\nAccept: text/csv\r\nCookie: basket=3\r\n";
    let question = get(BROWSER).replacen("\r\n", &format!("\r\n{more_headers}"), 1);
    for turn in 0..20 {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || the_code_of_the_page(&listener));
        let mut browser = TcpStream::connect(address).unwrap();
        browser.set_read_timeout(Some(PATIENCE)).unwrap();
        browser.write_all(question.as_bytes()).unwrap();
        let mut answer = Vec::new();
        let ended = browser.read_to_end(&mut answer).map(|_| ()).map_err(|error| error.kind());
        assert_eq!(ended, Ok(()), "turn {turn}, after {} bytes", answer.len());
        let start = answer.windows(4).position(|end| end == b"\r\n\r\n").unwrap() + 4;
        let body = out_of_chunks(&answer[start..]);
        let body = body.unwrap_or_else(|error| panic!("turn {turn}: {error}"));
        assert!(opened(&body) == rows.as_bytes(), "turn {turn}");
    }
}

/// Without this line, Nginx passes on what the visitor wrote.
#[test]
fn derived_our_files_for_nginx_write_the_address_of_the_visitor() {
    for file in
        [include_str!("nginx/my-site.conf"), include_str!("../shared/nginx/my-program.conf")]
    {
        let blocks: Vec<&str> = file.split("proxy_pass http://127.0.0.1:8080;").skip(1).collect();
        assert_eq!(blocks.len(), 1);
        let lines = blocks[0].split('}').next().unwrap();
        assert!(lines.contains("proxy_set_header X-Forwarded-For $remote_addr;"), "{lines}");
        // In HTTP/1.0, that it speaks otherwise, a page that was cut looks whole.
        assert!(lines.contains("proxy_http_version 1.1;"), "{lines}");
    }
}

#[test]
fn breaking_a_server_that_is_away_is_said() {
    let nobody = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap();
    let (head, body) = ask(proxy_of(nobody), &get(BROWSER));
    assert!(head.starts_with("http/1.1 502 "), "{head}");
    assert_eq!(body, b"the server behind this one gives no answer\n");
}

/// The program behind has a fault, and stops in the middle of its work: the visitor had an empty page, without a word.
#[test]
fn breaking_a_server_that_falls_without_an_answer_is_said() {
    let no_length = b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: many\r\n\r\n";
    let answers: [&[u8]; 6] = [
        b"",
        b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n",
        b"Segmentation fault 139\r\n\r\n",
        b"HTTP/1.1 OK\r\n\r\n",
        b"HTTP/1.1 100 Continue\r\n\r\n",
        no_length,
    ];
    for answer in answers {
        let (proxy, _questions) = in_front_of(answer.to_vec());
        let mut browser = TcpStream::connect(proxy).unwrap();
        browser.write_all(get(BROWSER).as_bytes()).unwrap();
        let mut answered = String::new();
        browser.read_to_string(&mut answered).unwrap();
        let last = answered.strip_prefix("HTTP/1.1 100 Continue\r\n\r\n").unwrap_or(&answered);
        let shown = String::from_utf8_lossy(answer);
        assert!(last.starts_with("HTTP/1.1 502 Bad Gateway\r\n"), "{shown}: {last}");
        let reason = "\r\n\r\nthe server behind this one gives no answer\n";
        assert!(last.ends_with(reason), "{shown}: {last}");
    }
}

/// It falls while a file is on its way. Closed on the rest of it, the connection would be cut, and the answer lost.
#[test]
fn breaking_a_server_that_falls_during_a_file_is_said() {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let proxy = proxy_of(server.local_addr().unwrap());
    thread::spawn(move || {
        let (mut connection, _) = server.accept().unwrap();
        connection.read_exact(&mut vec![0; 100_000]).unwrap();
    });
    let file = vec![b'x'; 8 << 20];
    let request = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", file.len());
    let mut browser = TcpStream::connect(proxy).unwrap();
    browser.write_all(&[request.as_bytes(), &file].concat()).unwrap();
    let mut answered = String::new();
    browser.read_to_string(&mut answered).unwrap();
    assert!(answered.starts_with("HTTP/1.1 502 Bad Gateway\r\n"), "{answered}");
}

/// Older servers cut a long header in two lines, and the page was lost with it.
#[test]
fn neutral_a_header_of_the_server_on_two_lines_comes_on_one() {
    let answer = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain;\r\n\t charset=utf-8\r\n\
        Content-Length: 2\r\nX-Notes: one\r\n two\r\n\r\nhi";
    let (proxy, _questions) = in_front_of(answer.to_vec());
    let (head, body) = ask(proxy, &get(BROWSER));
    assert!(head.contains("\r\ncontent-type: text/plain; charset=utf-8\r\n"), "{head}");
    assert!(head.contains("\r\nx-notes: one two\r\n"), "{head}");
    assert_eq!(body, b"hi");
}

/// Half a page that looks whole would stay in a cache.
#[test]
fn breaking_a_page_cut_by_the_server_has_no_end() {
    let mut answer = with_length("text/html", &page());
    answer.truncate(answer.len() - 100);
    let (proxy, _questions) = in_front_of(answer);
    let (_, body) = ask(proxy, &get(BROWSER));
    assert_eq!(out_of_chunks(&body).unwrap_err().kind(), ErrorKind::UnexpectedEof);
}

#[test]
fn neutral_what_gains_nothing_passes_as_it_is() {
    let small = with_length("text/html", b"<p>hi</p>");
    let picture = with_length("image/png", &page());
    let private = with_length("text/html\r\nCache-Control: no-transform", &page());
    let packed = with_length("text/html\r\nContent-Encoding: br", &page());
    let part = with_length("text/html", &page());
    let part = [b"HTTP/1.1 206", &part[12..]].concat();
    for answer in [small, picture, private, packed, part] {
        let body_start = answer.windows(4).position(|bytes| bytes == b"\r\n\r\n").unwrap() + 4;
        let (proxy, _questions) = in_front_of(answer.clone());
        let (head, body) = ask(proxy, &get(BROWSER));
        assert!(!head.contains("zstd"), "{head}");
        assert!(body == answer[body_start..], "{head}");
    }
}

/// A page that holds a secret asks for this, in capitals or on a line of its own.
#[test]
fn neutral_no_transform_is_heard_however_it_is_written() {
    for lines in [
        "Cache-Control: No-Transform",
        "cache-control: private, NO-TRANSFORM",
        "Cache-Control: private\r\nCache-Control: no-transform",
        "Cache-Control: max-age=5\r\nPragma: x\r\nCACHE-CONTROL:no-transform",
    ] {
        let (proxy, _questions) =
            in_front_of(with_length(&format!("text/html\r\n{lines}"), &page()));
        let (head, body) = ask(proxy, &get(BROWSER));
        assert!(!head.contains("zstd") && body == page(), "{lines}: {head}");
    }
}

/// An `.xlsx` has "xml" in its type, and grew. An `export.json.zst` may be announced as JSON, and is not a page to compress.
#[test]
fn neutral_what_is_compressed_already_passes_as_it_is() {
    let excel = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
    let word = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    for (path, content_type) in [
        ("/orders", excel),
        ("/letter", word),
        ("/export.json.zst", "application/json"),
        ("/logs/ACCESS.LOG.GZ?day=1", "text/plain"),
    ] {
        let (proxy, _questions) = in_front_of(with_length(content_type, &page()));
        let (head, body) = ask(proxy, &get(BROWSER).replace("GET /", &format!("GET {path}")));
        assert!(!head.contains("zstd") && head.contains("content-length: "), "{path}: {head}");
        assert_eq!(body, page());
    }
    for content_type in ["image/svg+xml", "Application/JSON; charset=utf-8", "application/ld+json"]
    {
        let (proxy, _questions) = in_front_of(with_length(content_type, &page()));
        let (head, _) = ask(proxy, &get(BROWSER));
        assert!(head.contains("\r\ncontent-encoding: zstd\r\n"), "{content_type}: {head}");
    }
}

#[test]
fn neutral_a_browser_that_does_not_open_zstd_gets_the_page() {
    for accepted in ["gzip, br", "zstd;q=0, gzip", "zstd;Q=0", "zstandard"] {
        let (proxy, questions) = in_front_of(with_length("text/html", &page()));
        let (head, body) = ask(proxy, &get(accepted));
        // A cache between us must not give this answer to the others.
        assert!(head.contains("\r\nvary: accept-encoding\r\n"), "{head}");
        assert!(!head.contains("content-encoding"), "{head}");
        assert_eq!(body, page());
        let question = String::from_utf8(questions.recv().unwrap()).unwrap();
        assert!(question.contains(&format!("\r\nAccept-Encoding: {accepted}\r\n")), "{question}");
    }
}

#[test]
fn inverse_what_the_browser_sends_reaches_the_server() {
    let (proxy, questions) = in_front_of(with_length("text/plain", b"thank you"));
    let form = "name=ada&text=hello";
    let request = format!("POST /form HTTP/1.1\r\nContent-Length: {}\r\n\r\n{form}", form.len());
    let (_, body) = ask(proxy, &request);
    assert_eq!(body, b"thank you");
    let question = String::from_utf8(questions.recv().unwrap()).unwrap();
    assert!(question.starts_with("POST /form HTTP/1.1\r\n"), "{question}");
    assert!(question.ends_with(&format!("\r\n\r\n{form}")), "{question}");
}

/// Programs that make a file as they send it do not know its length either.
#[test]
fn inverse_a_file_in_chunks_reaches_the_server_whole_with_its_length() {
    let mut request =
        "POST /form HTTP/1.1\r\nTransfer-Encoding: Chunked\r\n\r\n".to_owned().into_bytes();
    for chunk in page().chunks(4_999) {
        request.extend(format!("{:x}\r\n", chunk.len()).bytes());
        request.extend([chunk, b"\r\n"].concat());
    }
    request.extend(b"0\r\nLast: header\r\n\r\n");
    let (proxy, questions) = in_front_of(with_length("text/plain", b"thank you"));
    let (_, body) = ask(proxy, &String::from_utf8(request).unwrap());
    assert_eq!(body, b"thank you");
    let question = questions.recv().unwrap();
    let head_end = question.windows(4).position(|bytes| bytes == b"\r\n\r\n").unwrap() + 4;
    assert!(question[head_end..] == page());
    // Python, among others, reads no chunks: it saw an empty form.
    let head = String::from_utf8(question[..head_end].to_vec()).unwrap();
    assert!(head.contains(&format!("\r\nContent-Length: {}\r\n", page().len())), "{head}");
    assert!(!head.contains("Transfer-Encoding"), "{head}");
}

/// Nginx speaks HTTP/1.0 to the server behind it, unless it is told otherwise.
#[test]
fn derived_who_knows_no_chunks_gets_none() {
    let (proxy, _questions) = in_front_of(with_length("text/html", &page()));
    let (head, body) = ask(proxy, "GET / HTTP/1.0\r\nAccept-Encoding: zstd\r\n\r\n");
    assert!(!head.contains("transfer-encoding"), "{head}");
    assert_eq!(opened(&body), page());
}

/// `curl -I` shows what a browser would get, and not something else.
#[test]
fn derived_a_question_about_the_page_alone_has_the_same_headers_and_no_body() {
    let whole = with_length("text/html", &page());
    let end = whole.len() - page().len();
    for accepted in [BROWSER, "gzip"] {
        let (proxy, _questions) = in_front_of(whole.clone());
        let (expected, _) = ask(proxy, &get(accepted));
        let (proxy, _questions) = in_front_of(whole[..end].to_vec());
        let (head, body) = ask(proxy, &get(accepted).replace("GET", "HEAD"));
        assert_eq!((head, body), (expected, Vec::new()));
    }
}

/// A live page: each line is there when the server says it, and not at the end.
#[test]
fn derived_a_page_that_comes_in_pieces_is_shown_in_pieces() {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let proxy = proxy_of(server.local_addr().unwrap());
    let mut browser = TcpStream::connect(proxy).unwrap();
    browser.write_all(b"GET / HTTP/1.0\r\nAccept-Encoding: zstd\r\n\r\n").unwrap();
    let (mut connection, _) = server.accept().unwrap();
    connection.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n").unwrap();

    let mut reader = BufReader::new(browser);
    Head::read(&mut reader).unwrap().unwrap();
    let mut lines = BufReader::new(Decoder::new(reader));
    for number in 0..3 {
        let line = format!("data: {number}\n");
        connection.write_all(line.as_bytes()).unwrap();
        let mut shown = String::new();
        lines.read_line(&mut shown).unwrap();
        assert_eq!(shown, line);
    }
}

/// A chat or a game leaves HTTP, and then both sides speak when they like.
#[test]
fn derived_a_conversation_goes_both_ways() {
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let proxy = proxy_of(server.local_addr().unwrap());
    let mut browser = TcpStream::connect(proxy).unwrap();
    browser
        .write_all(b"GET /chat HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n")
        .unwrap();
    let (connection, _) = server.accept().unwrap();
    let mut from_browser = BufReader::new(&connection);
    let request = Head::read(&mut from_browser).unwrap().unwrap();
    assert_eq!(request.value("connection").as_deref(), Some("Upgrade"));
    Write::write_all(
        &mut &connection,
        b"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\n\r\n",
    )
    .unwrap();

    let mut from_server = BufReader::new(browser.try_clone().unwrap());
    let head = Head::read(&mut from_server).unwrap().unwrap();
    assert_eq!((head.status(), head.value("connection").as_deref()), (101, Some("Upgrade")));
    for word in ["hello\n", "are you there?\n"] {
        browser.write_all(word.as_bytes()).unwrap();
        let mut heard = String::new();
        from_browser.read_line(&mut heard).unwrap();
        assert_eq!(heard, word);
        Write::write_all(&mut &connection, b"yes\n").unwrap();
        heard.clear();
        from_server.read_line(&mut heard).unwrap();
        assert_eq!(heard, "yes\n");
    }
}
