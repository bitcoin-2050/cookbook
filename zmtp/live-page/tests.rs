use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use bitcoin2050_zmtp::{FrameReader, SocketType, encode_message, shake_hands};

use super::*;

const PATIENCE: Duration = Duration::from_secs(20);

fn start() -> (String, Board) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let board = Board::default();
    let shown = board.clone();
    thread::spawn(move || page::serve(&listener, &shown));
    (address, board)
}

fn visit(address: &str, request: &str) -> BufReader<TcpStream> {
    let mut visitor = TcpStream::connect(address).unwrap();
    visitor.set_read_timeout(Some(PATIENCE)).unwrap();
    visitor.write_all(request.as_bytes()).unwrap();
    BufReader::new(visitor)
}

fn get(address: &str, path: &str) -> String {
    let mut answer = String::new();
    let mut visitor =
        visit(address, &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8081\r\n\r\n"));
    visitor.read_to_string(&mut answer).unwrap();
    answer
}

/// The next event as it comes: its lines, without the empty one that ends it.
fn next_whole_event(visitor: &mut BufReader<TcpStream>) -> Vec<String> {
    // Signs of life go by for ever: an event that does not come is not waited for as long.
    let started = Instant::now();
    let lines = visitor.lines().map(Result::unwrap);
    let lines = lines.inspect(|_| assert!(started.elapsed() < PATIENCE, "no event comes"));
    lines.skip_while(|line| !line.starts_with("id: ")).take_while(|line| !line.is_empty()).collect()
}

/// The same, without the start of the program, that is before the number.
fn next_event(visitor: &mut BufReader<TcpStream>) -> Vec<String> {
    let mut event = next_whole_event(visitor);
    event[0] = format!("id: {}", event[0].split_once('-').unwrap().1);
    event
}

fn news(address: &str, headers: &str) -> BufReader<TcpStream> {
    visit(address, &format!("GET /news HTTP/1.1\r\n{headers}\r\n"))
}

#[test]
fn passing_a_message_reaches_the_page_when_it_comes() {
    let (address, board) = start();
    board.add("orders: two lamps".to_owned());
    let mut visitors = [news(&address, ""), news(&address, "")];
    for visitor in &mut visitors {
        assert_eq!(next_event(visitor), ["id: 0", "data: orders: two lamps"]);
    }
    board.add("orders: one chair".to_owned());
    for visitor in &mut visitors {
        assert_eq!(next_event(visitor), ["id: 1", "data: orders: one chair"]);
    }
}

#[test]
fn passing_the_messages_of_a_publisher_go_on_the_board() {
    let publisher = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = publisher.local_addr().unwrap().to_string();
    thread::spawn(move || {
        let (mut stream, _) = publisher.accept().unwrap();
        shake_hands(&mut stream, SocketType::Pub).unwrap();
        let mut listener = FrameReader::new(stream, 1024);
        listener.next_frame().unwrap().unwrap(); // what it wants to hear
        for (body, counter) in [("two lamps", 0_u32), ("one chair", 3)] {
            let parts = [&b"orders"[..], body.as_bytes(), &counter.to_le_bytes()];
            listener.stream_mut().write_all(&encode_message(&parts)).unwrap();
        }
    });
    let (page, board) = start();
    fill(&board, &address, "orders", &mut Counters::default()).unwrap();
    let mut visitor = news(&page, "");
    let shown: Vec<String> = (0..3).map(|_| next_event(&mut visitor).swap_remove(1)).collect();
    assert_eq!(
        shown,
        ["data: orders: two lamps", "data: (2 messages were lost)", "data: orders: one chair"]
    );
}

/// Who watches over the site asks for the start of the page alone. What follows it would be taken for the next answer.
#[test]
fn passing_a_request_for_the_start_alone_gets_no_page() {
    let (address, _board) = start();
    let answer_to = |request: &str| {
        let mut answer = String::new();
        visit(&address, &format!("{request} HTTP/1.1\r\n\r\n"))
            .read_to_string(&mut answer)
            .unwrap();
        answer
    };
    for path in ["/", "/other"] {
        let whole = answer_to(&format!("GET {path}"));
        let start = &whole[..whole.find("\r\n\r\n").unwrap() + 4];
        assert_eq!(answer_to(&format!("HEAD {path}")), start);
        assert!(whole.len() > start.len());
    }
    let news = answer_to("HEAD /news"); // it ends, and does not wait for the lines
    assert!(news.contains("Content-Type: text/event-stream\r\n"), "{news}");
    assert!(answer_to("POST /").starts_with("HTTP/1.1 405 Method Not Allowed\r\n"));
}

#[test]
fn breaking_an_unknown_page_and_a_request_without_an_end_are_answered() {
    let (address, _board) = start();
    assert!(get(&address, "/other").starts_with("HTTP/1.1 404 Not Found\r\n"));
    // 20 KB of cookies: more than the program looks at, and the answer still arrives whole.
    let long = format!("GET /other HTTP/1.1\r\nCookie: {}\r\n\r\n", "x".repeat(20_000));
    let mut answer = String::new();
    visit(&address, &long).read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 404 Not Found\r\n"), "{answer}");
}

/// The name of a hostile site is made to lead to 127.0.0.1, and its page, open in a browser of this machine, reads the orders. The browser says this name.
#[test]
fn breaking_a_site_whose_name_leads_here_reads_nothing() {
    let (address, board) = start();
    board.add("orders: two lamps".to_owned());
    // The first line alone: the news go on for ever.
    let answer_to = |path: &str, host: &str| {
        let mut status = String::new();
        let request = format!("GET {path} HTTP/1.1\r\nhost: {host}\r\n\r\n");
        visit(&address, &request).read_line(&mut status).unwrap();
        status
    };
    let names =
        ["evil.example", "evil.example:8081", "127.0.0.1.evil.example", "localhost.evil.example"];
    for host in names {
        for path in ["/news", "/"] {
            assert_eq!(answer_to(path, host), "HTTP/1.1 421 Misdirected Request\r\n", "{host}");
        }
    }
    let ours = [
        "127.0.0.1",
        "127.0.0.1:8081",
        "localhost:8081",
        "LOCALHOST",
        "[::1]:8081",
        "[::1]",
        "192.168.1.5:8081",
    ];
    for host in ours {
        for path in ["/news", "/"] {
            assert_eq!(answer_to(path, host), "HTTP/1.1 200 OK\r\n", "{host}");
        }
    }
}

/// A script in a message is shown, and does not run: the page writes it as text, and an event cannot be made inside another.
#[test]
fn breaking_a_message_cannot_make_an_event_of_its_own() {
    let (address, board) = start();
    board.add("first\n\nid: 99\ndata: false\r\revent: close".to_owned());
    let event = next_event(&mut news(&address, ""));
    assert_eq!(event[0], "id: 0");
    let is_data = |line: &String| line.starts_with("data: ") && !line.contains('\r');
    assert!(event[1..].iter().all(is_data), "{event:?}");
    assert!(get(&address, "/").contains("line.textContent = message.data"));
}

#[test]
fn neutral_a_visitor_who_sends_nothing_makes_nobody_wait() {
    let (address, board) = start();
    let _slow = visit(&address, "GET /ne");
    let started = Instant::now();
    board.add("orders: two lamps".to_owned());
    assert_eq!(next_event(&mut news(&address, ""))[1], "data: orders: two lamps");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn inverse_a_browser_that_calls_again_gets_what_it_missed_and_nothing_twice() {
    let (address, board) = start();
    for number in 0..5 {
        board.add(number.to_string());
    }
    let mut visitor = news(&address, "");
    let third = std::iter::repeat_with(|| next_whole_event(&mut visitor)).nth(2).unwrap();
    let last_seen = format!("Last-Event-ID: {}\r\n", third[0].strip_prefix("id: ").unwrap());
    let mut visitor = news(&address, &last_seen);
    assert_eq!(next_event(&mut visitor), ["id: 3", "data: 3"]);
    assert_eq!(next_event(&mut visitor), ["id: 4", "data: 4"]);
    // It was away for long: the first ones are gone, and it is told how many.
    for number in 5..150 {
        board.add(number.to_string());
    }
    let mut visitor = news(&address, &last_seen);
    assert_eq!(next_event(&mut visitor), ["id: 49", "data: (47 messages were missed)"]);
    assert_eq!(next_event(&mut visitor), ["id: 50", "data: 50"]);
}

/// The program was started again, and its numbers with it: the tablet on the wall has one line of before, and none of these.
/// The browser gives up when the server in front says that the program is not there. The page calls again then, with an address of its own.
/// Once this new line is cut too, the browser says in the header what it had since.
#[test]
fn inverse_a_page_that_calls_again_by_itself_gets_what_it_missed_and_nothing_twice() {
    let (address, board) = start();
    for line in ["one", "two", "three"] {
        board.add(line.to_owned());
    }
    let id = |event: &[String]| event[0].strip_prefix("id: ").unwrap().to_owned();
    let mut visitor = news(&address, "");
    let [first, second] = [(); 2].map(|()| next_whole_event(&mut visitor));
    let request = format!("GET /news?after={} HTTP/1.1\r\n", id(&first));
    let mut by_the_page = visit(&address, &format!("{request}\r\n"));
    assert_eq!(next_whole_event(&mut by_the_page), second);
    let header = format!("Last-Event-ID: {}\r\n", id(&second));
    let mut by_the_browser = visit(&address, &format!("{request}{header}\r\n"));
    assert_eq!(next_event(&mut by_the_browser), ["id: 2", "data: three"]);
}

/// A link in a mail brings words of its own behind the address.
#[test]
fn neutral_what_follows_the_address_of_the_page_changes_nothing() {
    let (address, _board) = start();
    assert_eq!(get(&address, "/?from=mail"), get(&address, "/"));
}

#[test]
fn inverse_a_browser_that_knew_another_start_sees_all_of_this_one() {
    let (old_address, old_board) = start();
    old_board.add("order A".to_owned());
    let last = next_whole_event(&mut news(&old_address, "")).swap_remove(0);
    let (address, board) = start();
    board.add("order B, urgent".to_owned());
    let own = next_whole_event(&mut news(&address, "")).swap_remove(0);
    let own_start = own.strip_prefix("id: ").unwrap().strip_suffix("-0").unwrap();
    let of_another_start = last.strip_prefix("id: ").unwrap().to_owned();
    // Nor does a number that never was keep anybody waiting.
    let never_was = ["-x", "-700", "-18446744073709551615"].map(|end| format!("{own_start}{end}"));
    let last_seen = ["", "0", "-1"].map(str::to_owned).into_iter().chain(never_was);
    for last_seen in last_seen.chain([of_another_start]) {
        let mut visitor = news(&address, &format!("Last-Event-ID: {last_seen}\r\n"));
        assert_eq!(next_event(&mut visitor), ["id: 0", "data: order B, urgent"], "{last_seen}");
    }
}

#[test]
fn derived_whoever_comes_late_sees_the_last_hundred() {
    let (address, board) = start();
    for number in 0..250 {
        board.add(number.to_string());
    }
    let mut visitor = news(&address, "");
    assert_eq!(next_event(&mut visitor), ["id: 150", "data: 150"]);
    let last = std::iter::from_fn(|| Some(next_event(&mut visitor))).nth(98).unwrap();
    assert_eq!(last, ["id: 249", "data: 249"]);
}
