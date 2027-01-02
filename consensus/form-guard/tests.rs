use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::guard::{MAX_DOUBLINGS, Question, Refusal, TRIES, stamped};
use crate::server::{MOST_AWAITED, NOT_KEPT, OUR_HEADER, request};

const NOW: u64 = 1_800_000_000;
const ANA: &str = "203.0.113.7";

/// The same secret at each run: the same numbers pass, and the same ones do not.
fn guard() -> Guard {
    Guard::with_secret([1; 32])
}

/// A message with its work, for a question asked now.
fn honest(guard: &mut Guard, message: &str, now: u64) -> String {
    stamped(&guard.question(now, ANA), message)
}

/// Takes that many honest messages.
fn flood(guard: &mut Guard, count: usize, now: u64) {
    for number in 0..count {
        let sent = honest(guard, &format!("message {number}"), now);
        guard.take(&sent, now, ANA).unwrap();
    }
}

#[test]
fn passing_a_message_with_its_work_is_taken() {
    let mut guard = guard();
    let text = "Hello,\nare you open on Sunday? 5 € is fine";
    let sent = honest(&mut guard, text, NOW);
    assert_eq!(guard.take(&sent, NOW + 5, ANA), Ok(text));
}

#[test]
fn breaking_a_message_without_its_work_is_refused() {
    let mut guard = guard();
    let question = guard.question(NOW, ANA).text;
    for number in 0..10 {
        let sent = format!("{question} {number} buy now");
        assert_eq!(guard.take(&sent, NOW, ANA), Err(Refusal::WithoutItsWork));
    }
    // The work of a message is that of no other one.
    let changed = honest(&mut guard, "hello", NOW).replace("hello", "buy now");
    assert_eq!(guard.take(&changed, NOW, ANA), Err(Refusal::WithoutItsWork));
}

#[test]
fn breaking_the_same_message_twice_a_late_one_and_a_made_up_question_are_refused() {
    let mut guard = guard();
    let sent = honest(&mut guard, "hello", NOW);
    assert_eq!(guard.take(&sent, NOW + 601, ANA), Err(Refusal::TooLate));
    assert_eq!(guard.take(&sent, NOW + 600, ANA), Ok("hello"));
    assert_eq!(guard.take(&sent, NOW + 600, ANA), Err(Refusal::SentAlready));

    // An easier question than ours, or that of another server.
    let easier = format!("1.{NOW}.207fffff.{} 0 hello", "0".repeat(64));
    assert_eq!(guard.take(&easier, NOW, ANA), Err(Refusal::NotOurQuestion));
    let elsewhere = honest(&mut Guard::with_secret([2; 32]), "hello", NOW);
    assert_eq!(guard.take(&elsewhere, NOW, ANA), Err(Refusal::NotOurQuestion));
    assert_eq!(guard.take("hello", NOW, ANA), Err(Refusal::Unreadable));
}

/// The seal of a question is in hexadecimal, that capitals write as well: with one letter changed, the same question took one more message, and that for
/// each of its letters.
#[test]
fn breaking_a_question_serves_once_however_its_seal_is_written() {
    let mut guard = guard();
    let question = guard.question(NOW, ANA);
    let first = stamped(&question, "hello");
    assert_eq!(guard.take(&first, NOW, ANA), Ok("hello"));
    let (signed, seal) = question.text.rsplit_once('.').unwrap();
    let letter = seal.find(char::is_alphabetic).unwrap();
    let mut one_capital = seal.to_owned();
    one_capital[letter..=letter].make_ascii_uppercase();
    for seal in [seal.to_ascii_uppercase(), one_capital] {
        let again = Question { text: format!("{signed}.{seal}"), target: question.target };
        let sent = stamped(&again, "buy now");
        assert_eq!(guard.take(&sent, NOW, ANA), Err(Refusal::SentAlready), "{seal}");
    }
}

/// `required`, in the page, stops the click of a customer, and nobody else.
#[test]
fn breaking_a_message_without_a_word_is_refused() {
    let mut guard = guard();
    for nothing in ["", "   ", " \r\n\t\u{a0}"] {
        let sent = honest(&mut guard, nothing, NOW);
        assert_eq!(guard.take(&sent, NOW, ANA), Err(Refusal::Empty), "{nothing:?}");
    }
    let sent = honest(&mut guard, " ? ", NOW);
    assert_eq!(guard.take(&sent, NOW, ANA), Ok(" ? "));
}

/// A robot asks for forty questions while they are cheap, then answers them all: the first three pass, and the others are too cheap by then.
#[test]
fn breaking_questions_asked_in_advance_do_not_keep_their_price() {
    let mut guard = guard();
    let questions: Vec<_> = (0..40).map(|_| guard.question(NOW, ANA)).collect();
    let answers: Vec<_> = questions
        .iter()
        .map(|question| guard.take(&stamped(question, "buy now"), NOW + 1, ANA).map(str::to_owned))
        .collect();
    assert!(answers[..3].iter().all(Result::is_ok));
    assert!(answers[3..].iter().all(|answer| *answer == Err(Refusal::PriceWentUp)));
    // The page then asks again, does more work, and the message passes.
    let sent = honest(&mut guard, "hello", NOW + 1);
    assert_eq!(guard.take(&sent, NOW + 1, ANA), Ok("hello"));
}

#[test]
fn neutral_those_who_only_ask_raise_no_price() {
    let mut guard = guard();
    let before = guard.question(NOW, ANA).target;
    for _ in 0..1_000 {
        guard.question(NOW, ANA);
    }
    assert_eq!(guard.question(NOW, ANA).target, before);
}

#[test]
fn inverse_the_price_goes_up_in_a_flood_and_comes_down_after_it() {
    let mut guard = guard();
    assert_eq!(guard.price(NOW, ANA).get(), TRIES);
    flood(&mut guard, 7, NOW);
    assert_eq!(guard.price(NOW, ANA).get(), 4 * TRIES);
    // However many they are, the server never asks for the impossible.
    flood(&mut guard, 20, NOW);
    assert_eq!(guard.price(NOW, ANA).get(), TRIES << MAX_DOUBLINGS);
    assert_eq!(guard.price(NOW + 60, ANA).get(), TRIES);
}

/// Ana floods the form. Ben pays what he paid before, and she does not become somebody else by another address of her own line.
#[test]
fn neutral_the_flood_of_one_visitor_costs_nothing_to_the_others() {
    let mut guard = guard();
    let (hers, her_other, bens) = ("2001:db8:1:2::3", "2001:db8:1:2:ffff::9", "2001:db8:1:3::3");
    for number in 0..12 {
        let sent = stamped(&guard.question(NOW, hers), &format!("message {number}"));
        guard.take(&sent, NOW, hers).unwrap();
    }
    assert_eq!(guard.price(NOW, her_other).get(), TRIES << MAX_DOUBLINGS);
    assert_eq!(guard.price(NOW, bens).get(), TRIES);
}

/// A server that listens to both kinds of addresses at once writes those of IPv4 in the form of IPv6, `::ffff:198.51.100.7`: their first half is the same, and
/// all of them paid for the one who sends too much.
#[test]
fn neutral_two_visitors_of_ipv4_are_two_on_a_server_in_ipv6() {
    let mut guard = guard();
    let (hers, bens) = ("::ffff:198.51.100.7", "::ffff:203.0.113.9");
    for _ in 0..12 {
        let sent = stamped(&guard.question(NOW, hers), "buy now");
        guard.take(&sent, NOW, hers).unwrap();
    }
    assert_eq!(guard.price(NOW, bens).get(), TRIES);
    // And she is the same visitor, whichever way her address is written.
    assert_eq!(guard.price(NOW, "198.51.100.7").get(), TRIES << MAX_DOUBLINGS);
}

/// From a thousand places at once, nobody can say who is honest: each message costs more, to everybody.
#[test]
fn inverse_a_flood_from_everywhere_raises_the_price_of_all() {
    let mut guard = guard();
    for number in 0..60 {
        let address = format!("198.51.100.{number}");
        let sent = stamped(&guard.question(NOW, &address), "buy now");
        guard.take(&sent, NOW, &address).unwrap();
    }
    assert_eq!(guard.price(NOW, ANA).get(), 2 * TRIES);
}

/// A server in a thread of its own.
fn server_that(keep: Arc<Keep>, patience: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || serve(&listener, Guard::new().unwrap(), &keep, patience));
    address
}

/// The same, and the messages that it kept.
fn server(patience: Duration) -> (String, Arc<Mutex<Vec<String>>>) {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let copy = Arc::clone(&kept);
    let keep: Arc<Keep> = Arc::new(move |message: &str| {
        copy.lock().unwrap().push(message.to_owned());
        Ok(())
    });
    (server_that(keep, patience), kept)
}

/// Everything that a client receives for these bytes.
fn answer_to(server: &str, request: &[u8]) -> String {
    let mut client = TcpStream::connect(server).unwrap();
    client.write_all(request).unwrap();
    let mut answer = String::new();
    io::Read::read_to_string(&mut client, &mut answer).unwrap();
    answer
}

/// Clients who say nothing, three times as many as we wait for: those who are sent away hold no thread long before their time is over, on Windows too, where
/// closing a connection does not wake the thread that reads it.
#[test]
fn breaking_clients_who_are_sent_away_hold_no_thread() {
    let keep: Arc<Keep> = Arc::new(|_: &str| Ok(()));
    // A thread has the function that keeps the messages for as long as it runs. So have the server, and this test.
    let threads = || Arc::strong_count(&keep) - 2;
    let server = server_that(Arc::clone(&keep), 6 * PATIENCE);

    let silent = [(); 3 * MOST_AWAITED].map(|()| TcpStream::connect(&server).unwrap());
    request(&server, "GET /", "").unwrap(); // it came after them all

    let started = Instant::now();
    while threads() > MOST_AWAITED {
        assert!(started.elapsed() < 3 * PATIENCE, "{} threads", threads());
        thread::sleep(Duration::from_millis(5));
    }
    drop(silent);
}

/// The disk is full: the customer reads a sentence, and knows that the message did not arrive.
#[test]
fn breaking_a_message_that_cannot_be_kept_is_told() {
    let full: Arc<Keep> = Arc::new(|_| Err(io::Error::from(io::ErrorKind::StorageFull)));
    let server = server_that(full, PATIENCE);
    assert_eq!(send(&server, "hello").unwrap_err().to_string(), NOT_KEPT);
    let question = answer_to(&server, b"GET /question HTTP/1.1\r\n\r\n");
    let (question, target) = question.rsplit_once("\r\n\r\n").unwrap().1.split_once(' ').unwrap();
    let target = bitcoin2050_primitives::hex::decode(target).unwrap().try_into().unwrap();
    let target = bitcoin2050_consensus::U256::from_big_endian_bytes(target);
    let sent = stamped(&Question { text: question.to_owned(), target }, "hello");
    let length = sent.len();
    let answer = answer_to(
        &server,
        format!("POST /send HTTP/1.1\r\nContent-Length: {length}\r\n\r\n{sent}").as_bytes(),
    );
    assert!(answer.starts_with("HTTP/1.1 500 ") && answer.ends_with(NOT_KEPT), "{answer}");
}

/// Our program is stopped, and Nginx answers in its place.
#[test]
fn breaking_the_error_of_a_web_server_in_front_is_not_repeated() {
    let nginx = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = nginx.local_addr().unwrap().to_string();
    thread::spawn(move || {
        for client in nginx.incoming() {
            let mut client = client.unwrap();
            let page = "<html><h1>502 Bad Gateway</h1></html>";
            let length = page.len();
            write!(client, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: {length}\r\n\r\n{page}")
                .unwrap();
            client.shutdown(std::net::Shutdown::Write).unwrap();
            io::copy(&mut client, &mut io::sink()).unwrap();
        }
    });
    let refusal = send(&address, "hello").unwrap_err().to_string();
    assert_eq!(refusal, format!("{address}: the form does not answer there: try again later"));
}

/// The administrator finds the reason with the name of the folder.
#[test]
fn breaking_a_folder_that_is_gone_is_named() {
    let folder = std::env::temp_dir().join(format!("form-guard-{}-gone", std::process::id()));
    let words_of_the_system = fs::read_dir(&folder).unwrap_err();
    let error = keep_in(&folder, "hello").unwrap_err();
    assert_eq!(error.to_string(), format!("{}: {words_of_the_system}", folder.display()));
}

/// Through the connection, as a browser does; and the page writes what the server reads.
#[test]
fn derived_the_server_and_its_page_speak_the_same_language() {
    let (server, kept) = server(PATIENCE);
    assert_eq!(send(&server, "hello").unwrap(), "thank you, it is sent");
    assert_eq!(*kept.lock().unwrap(), ["hello"]);
    let refusal = request(&server, "POST /send", "hello").unwrap_err().to_string();
    assert_eq!(refusal, "a question, a number and a message are expected");
    // Nginx says who asks: this visitor sends too much, and is asked for more.
    for _ in 0..3 {
        send(&server, "hello").unwrap();
    }
    let target_for = |visitor: &str| {
        let question = format!("GET /question HTTP/1.1\r\nX-Real-IP: {visitor}\r\n\r\n");
        let mut client = TcpStream::connect(&server).unwrap();
        client.write_all(question.as_bytes()).unwrap();
        let mut answer = String::new();
        io::Read::read_to_string(&mut client, &mut answer).unwrap();
        answer.rsplit(' ').next().unwrap().to_owned()
    };
    assert!(target_for("") < target_for(ANA));
    let page = request(&server, "GET /", "").unwrap();
    assert!(page.contains("`${question} ${number} ${message}`"));
    assert!(page.contains("answer.status !== 409"));
    assert!(page.contains(&format!("answer.headers.has(\"{OUR_HEADER}\")")));
}

/// Every refusal is said: the connection is not simply cut.
#[test]
fn breaking_a_request_that_makes_no_sense_gets_an_answer() {
    let (server, kept) = server(PATIENCE);
    let too_long = "x".repeat(70_000);
    let refusal = request(&server, "POST /send", &too_long).unwrap_err().to_string();
    assert_eq!(refusal, "this message is too long");
    let long_cookie = format!("GET /question HTTP/1.1\r\nCookie: {}\r\n\r\n", "c".repeat(20_000));
    for (request, expected) in [
        (&b"POST /send HTTP/1.1\r\nContent-Length: 4\r\n\r\n\xff\xfe\xff\xfe"[..], "HTTP/1.1 400 "),
        (b"POST /send HTTP/1.1\r\nContent-Length: abc\r\n\r\n", "HTTP/1.1 400 "),
        (b"\r\n\r\n", "HTTP/1.1 200 "),
        (long_cookie.as_bytes(), "HTTP/1.1 431 "),
    ] {
        let mut client = TcpStream::connect(&server).unwrap();
        client.write_all(request).unwrap();
        let mut answer = String::new();
        io::Read::read_to_string(&mut client, &mut answer).unwrap();
        assert!(answer.starts_with(expected), "{answer}");
    }
    assert!(kept.lock().unwrap().is_empty());
}

/// Twenty clients send a letter now and then, for as long as they are let. Another visitor is served at once, and the slow ones are cut.
#[test]
fn breaking_slow_clients_make_nobody_wait_and_are_cut() {
    // One after the other, they would keep the next one for this long at least: far more than what a busy computer takes to answer.
    let patience_with_each = Duration::from_secs(3);
    let (server, _) = server(patience_with_each);
    request(&server, "GET /question", "").unwrap(); // the server has begun: its start is no wait
    let start = b"POST /send HTTP/1.1\r\nContent-Length: 1000\r\n\r\n";
    let mut slow: Vec<TcpStream> = (0..20).map(|_| TcpStream::connect(&server).unwrap()).collect();
    for client in &mut slow {
        client.write_all(start).unwrap();
    }
    let asked = Instant::now();
    request(&server, "GET /question", "").unwrap();
    assert!(asked.elapsed() < patience_with_each * 2 / 3, "{:?}", asked.elapsed());

    let started = Instant::now();
    while slow.iter_mut().any(|client| client.write_all(b"a").is_ok()) {
        assert!(started.elapsed() < Duration::from_secs(20), "they are still there");
        thread::sleep(Duration::from_millis(50));
    }
}

/// Whoever opens every place and says nothing kept the customers out for five seconds, and could begin again.
#[test]
fn breaking_silent_clients_do_not_keep_the_next_one_out() {
    let (server, kept) = server(PATIENCE);
    let silent: Vec<TcpStream> = (0..50).map(|_| TcpStream::connect(&server).unwrap()).collect();
    assert_eq!(send(&server, "hello").unwrap(), "thank you, it is sent");
    assert_eq!(*kept.lock().unwrap(), ["hello"]);
    // The last ones who came still have their time.
    let mut last = silent.last().unwrap();
    last.write_all(b"GET /question HTTP/1.1\r\n\r\n").unwrap();
    let mut answer = String::new();
    io::Read::read_to_string(&mut last, &mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
}

#[test]
fn neutral_a_message_is_never_a_name() {
    let folder: PathBuf = std::env::temp_dir().join(format!("form-guard-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    keep_in(&folder, "../../.profile").unwrap();
    keep_in(&folder, "second").unwrap();
    let mut files: Vec<_> =
        fs::read_dir(&folder).unwrap().map(|file| file.unwrap().path()).collect();
    files.sort();
    let texts: Vec<String> = files.iter().map(|file| fs::read_to_string(file).unwrap()).collect();
    #[cfg(unix)]
    for file in &files {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(texts, ["../../.profile", "second"]);
}

/// The clock of some systems counts in microseconds: two customers who press the button together had one name for their two messages, and one was lost.
#[test]
fn breaking_messages_of_one_instant_are_all_kept() {
    const CUSTOMERS: usize = 16;
    const TIMES: usize = 4;
    let folder = std::env::temp_dir().join(format!("form-guard-instant-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let together = std::sync::Barrier::new(CUSTOMERS);
    let send_some = || {
        let kept = (0..TIMES).map(|_| {
            together.wait();
            keep_in(&folder, "hello")
        });
        kept.filter_map(Result::err).map(|error| error.to_string()).collect::<Vec<_>>()
    };
    let failures: Vec<String> = thread::scope(|scope| {
        let customers: Vec<_> = (0..CUSTOMERS).map(|_| scope.spawn(send_some)).collect();
        customers.into_iter().flat_map(|customer| customer.join().unwrap()).collect()
    });
    let kept = fs::read_dir(&folder).unwrap().count();
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!((failures, kept), (vec![], CUSTOMERS * TIMES));
}
