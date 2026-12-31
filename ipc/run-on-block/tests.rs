use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};

use std::thread;
use std::time::Duration;

use super::*;
use blocks::PAUSE_BEFORE_CALLING_AGAIN;
use fake_node::{FakeNode, serve_on};

#[path = "../fake-node.rs"]
mod fake_node;

/// What the node gives for a wait: a height and a hash, or nothing when it stops.
type Tip = Option<(i32, Vec<u8>)>;

/// The hash of a block here is its height, thirty-two times.
fn tip(height: u8) -> (i32, Vec<u8>) {
    (height.into(), vec![height; 32])
}

fn hash_of(height: u8) -> String {
    format!("{height:02x}").repeat(32)
}

fn socket_of(test: &str) -> PathBuf {
    // A path to a socket takes 104 bytes at most.
    PathBuf::from("/tmp").join(format!("on-block-{}-{test}", std::process::id()))
}

/// The news of a node that gives these tips, one for each wait, then fails, and is called again twice.
fn news_of(test: &str, tips: &[Tip]) -> Watched {
    let socket = socket_of(test);
    let node = FakeNode::changed(|node| node.tips = tips.iter().cloned().collect());
    serve_on(&socket, node, 3);
    let (sender, news) = channel();
    let watched = socket.clone();
    thread::spawn(move || {
        watch(&watched, |news| {
            // The test may be over.
            let _ = sender.send(news.clone());
        })
    });
    Watched { socket, news }
}

/// What the program tells of a node, whose socket is removed at the end.
struct Watched {
    socket: PathBuf,
    news: Receiver<News>,
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
    }
}

impl Watched {
    fn next(&self) -> News {
        self.news.recv_timeout(Duration::from_secs(20)).unwrap()
    }
}

#[test]
fn passing_the_last_block_is_told_first_then_each_new_one() {
    let news = news_of("passing", &[Some(tip(7)), Some(tip(8))]);
    assert_eq!(news.next(), News::Up { height: 7, hash: hash_of(7) });
    assert_eq!(news.next(), News::Block { height: 8, hash: hash_of(8) });
}

#[test]
fn breaking_a_node_that_is_not_there_is_told_once_with_the_reason() {
    let (sender, news) = channel();
    let socket = socket_of("breaking");
    thread::spawn(move || watch(&socket, |news| sender.send(news.clone()).unwrap()));
    let reason = "socket: No such file or directory (os error 2)".to_owned();
    assert_eq!(news.recv().unwrap(), News::Down { reason });
    let nothing_more = Err(RecvTimeoutError::Timeout);
    assert_eq!(news.recv_timeout(2 * PAUSE_BEFORE_CALLING_AGAIN), nothing_more);
}

#[test]
fn neutral_a_minute_without_a_block_is_no_news() {
    let news = news_of("neutral", &[Some(tip(7)), Some(tip(7)), Some(tip(7)), Some(tip(8))]);
    news.next();
    assert_eq!(news.next(), News::Block { height: 8, hash: hash_of(8) });
}

#[test]
fn inverse_a_node_that_comes_back_is_told_too() {
    // `None` is a node that stops.
    let news = news_of("inverse", &[Some(tip(7)), None, Some(tip(9))]);
    assert_eq!(news.next(), News::Up { height: 7, hash: hash_of(7) });
    assert_eq!(news.next(), News::Down { reason: "it stops".to_owned() });
    assert_eq!(news.next(), News::Up { height: 9, hash: hash_of(9) });
    assert!(matches!(news.next(), News::Down { reason } if reason.contains("no tip is left")));
}

#[test]
fn derived_the_command_gets_its_own_arguments_then_the_news() {
    let file = socket_of("derived");
    let script = r#"printf '%s ' "$@" >> "$0""#;
    let arguments = ["-c", script, file.to_str().unwrap(), "mine"].map(str::to_owned);
    run_command("sh", &arguments, &News::Block { height: 8, hash: hash_of(8) });
    run_command("sh", &arguments, &News::Down { reason: "it stops".to_owned() });
    let written = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(written, format!("mine block 8 {} mine down it stops ", hash_of(8)));
}
