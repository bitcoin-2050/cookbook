use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;

use super::*;
use fake_node::{FakeNode, connect, serve_on};
use health::{Health, LONGEST_TIME_WITHOUT_A_BLOCK, ask, serve};

#[path = "../fake-node.rs"]
mod fake_node;

const A_MINUTE: Duration = Duration::from_secs(60);

/// A node whose last block has this age.
fn node(block_age: Duration, peers: u64) -> Arc<FakeNode> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let time = now.as_secs() - block_age.as_secs();
    let chain = json!({"blocks": 113, "time": time, "initialblockdownload": false});
    let answers = [
        ("getblockchaininfo", chain),
        ("getnetworkinfo", json!({"connections": peers})),
        ("getmempoolinfo", json!({"size": 42})),
    ];
    let commands = answers.map(|(name, result)| (name, json!({"result": result}).to_string()));
    FakeNode::changed(|node| node.commands = commands.to_vec())
}

/// The page, with a node on the socket or with nothing there.
fn open(test: &str, node: Option<Arc<FakeNode>>) -> TcpStream {
    // A path to a socket takes 104 bytes at most.
    let socket = PathBuf::from("/tmp").join(format!("health-{}-{test}", std::process::id()));
    if let Some(node) = node {
        serve_on(&socket, node, 1);
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || serve(&listener, &socket));
    let visitor = TcpStream::connect(address).unwrap();
    visitor.set_read_timeout(Some(A_MINUTE)).unwrap();
    visitor
}

/// The status and the body of an answer.
fn answer_to(mut visitor: TcpStream) -> (String, String) {
    let mut answer = String::new();
    visitor.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    (head.lines().next().unwrap().to_owned(), body.to_owned())
}

fn get(test: &str, path: &str, node: Option<Arc<FakeNode>>) -> (String, String) {
    let mut visitor = open(test, node);
    write!(visitor, "GET {path} HTTP/1.1\r\nHost: test\r\n\r\n").unwrap();
    visitor.shutdown(std::net::Shutdown::Write).unwrap();
    answer_to(visitor)
}

#[test]
fn passing_a_node_that_is_well_answers_200() {
    let (status, body) = get("passing", "/health", Some(node(9 * A_MINUTE, 10)));
    assert_eq!((status.as_str(), body.as_str()), ("HTTP/1.1 200 OK", "the node is well\n"));
}

#[test]
fn breaking_a_node_that_is_gone_or_alone_or_late_answers_503_with_the_reason() {
    let trouble = |test: &str, node: Option<Arc<FakeNode>>| {
        let (status, body) = get(test, "/health", node);
        assert_eq!(status, "HTTP/1.1 503 Service Unavailable");
        body
    };
    let gone = "the node does not answer: socket: No such file or directory (os error 2)\n";
    assert_eq!(trouble("gone", None), gone);
    assert_eq!(trouble("alone", Some(node(A_MINUTE, 0))), "the node is alone: no peer\n");
    assert_eq!(trouble("late", Some(node(200 * A_MINUTE, 10))), "no block for 200 minutes\n");
}

#[test]
fn breaking_a_node_that_does_not_know_a_command_says_which_one() {
    let error = ask(&connect(&FakeNode::good()).make_rpc().unwrap()).unwrap_err();
    assert_eq!(error.to_string(), "the node refuses getblockchaininfo: Method not found");
}

#[test]
fn neutral_the_page_opens_even_when_the_node_is_gone() {
    let (status, body) = get("neutral", "/", None);
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert!(body.contains("<h1>the node does not answer"), "{body}");
}

#[test]
fn inverse_what_the_node_says_is_what_the_page_shows() {
    let (_, body) = get("inverse", "/", Some(node(9 * A_MINUTE, 10)));
    let shown =
        "<h1>The node is well</h1><p>Height 113, 9 minutes ago<p>10 peers<p>42 transactions wait";
    assert!(body.contains(shown), "{body}");
}

#[test]
fn derived_two_hours_is_the_last_moment_that_is_well() {
    let node = connect(&node(A_MINUTE, 10));
    let mut health = ask(&node.make_rpc().unwrap()).unwrap();
    health.block_age = LONGEST_TIME_WITHOUT_A_BLOCK;
    assert!(health.check().is_ok());
    health.block_age += Duration::from_secs(1);
    assert!(health.check().is_err());
    health = Health { is_catching_up: true, block_age: A_MINUTE, ..health };
    let trouble = health.check().unwrap_err();
    assert_eq!(trouble, "the node is catching up, at height 113");
}

/// A browser with ten kilobytes of cookies, and a request that comes in two halves: both read the whole answer.
#[test]
fn breaking_a_request_that_is_long_or_slow_loses_no_answer() {
    let mut visitor = open("long", Some(node(A_MINUTE, 10)));
    let cookies = "x".repeat(10_000);
    write!(visitor, "GET /health HTTP/1.1\r\nCookie: {cookies}\r\n").unwrap();
    thread::sleep(Duration::from_millis(100));
    write!(visitor, "Host: test\r\n\r\n").unwrap();
    visitor.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(answer_to(visitor), ("HTTP/1.1 200 OK".to_owned(), "the node is well\n".to_owned()));
}

/// Longer than the program looks at: what is left has to be read all the same, or the connection is cut before the answer is.
#[test]
fn breaking_a_request_of_a_hundred_kilobytes_loses_no_answer() {
    let mut visitor = open("longest", Some(node(A_MINUTE, 10)));
    let cookies = "x".repeat(100_000);
    write!(visitor, "GET /health HTTP/1.1\r\nCookie: {cookies}\r\n\r\n").unwrap();
    assert_eq!(answer_to(visitor), ("HTTP/1.1 200 OK".to_owned(), "the node is well\n".to_owned()));
}

#[test]
fn neutral_a_visitor_who_says_nothing_makes_nobody_wait() {
    let silent = open("silent", None);
    let mut other = TcpStream::connect(silent.peer_addr().unwrap()).unwrap();
    let started = Instant::now();
    write!(other, "GET /other HTTP/1.1\r\n\r\n").unwrap();
    other.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(answer_to(other).0, "HTTP/1.1 404 Not Found");
    assert!(started.elapsed() < Duration::from_secs(5));
}

/// As many lines as the program takes, all open and silent. Whoever watches the node must not be hung up on: they would think that it is dead.
#[test]
fn breaking_a_crowd_that_says_nothing_never_sends_a_visitor_away() {
    let first = open("crowd", None);
    let door = first.peer_addr().unwrap();
    let mut crowd = vec![first];
    crowd.extend((0..120).map(|_| TcpStream::connect(door).unwrap()));
    let started = Instant::now();
    let mut visitor = TcpStream::connect(door).unwrap();
    write!(visitor, "GET /other HTTP/1.1\r\n\r\n").unwrap();
    assert_eq!(answer_to(visitor).0, "HTTP/1.1 404 Not Found");
    assert!(started.elapsed() < Duration::from_secs(8), "{:?}", started.elapsed());
    drop(crowd);
}

/// Linux makes a caller wait when every place at the door of the node is taken. macOS says "refused", as when nobody is there.
#[cfg(not(target_os = "linux"))]
mod at_a_full_door {
    use std::fs;
    use std::os::unix::net::{UnixListener, UnixStream};

    use super::fake_node::serve_from;
    use super::health::look;
    use super::*;

    /// The node was said to be dead, to whoever is woken up in the night for that.
    #[test]
    fn breaking_visitors_who_come_together_do_not_make_a_node_look_dead() {
        let door = PathBuf::from("/tmp").join(format!("health-{}-full", std::process::id()));
        let listener = UnixListener::bind(&door).unwrap();
        let mut waiting = Vec::new();
        while let Ok(caller) = UnixStream::connect(&door) {
            waiting.push(caller);
        }
        let visitors = [(); 20].map(|()| {
            let door = door.clone();
            thread::spawn(move || {
                look(&door).map(|health| health.height).map_err(|error| error.to_string())
            })
        });
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            for _ in &waiting {
                listener.accept().unwrap();
            }
            serve_from(&listener, &node(A_MINUTE, 10), 20);
        });
        let heights = visitors.map(|visitor| visitor.join().unwrap());
        fs::remove_file(&door).unwrap();
        assert!(heights.iter().all(|height| *height == Ok(113)), "{heights:?}");
    }
}
