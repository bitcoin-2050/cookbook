use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::channel;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use bitcoin2050_zmtp::{FrameReader, Ping, SocketType, Subscription, encode_message, shake_hands};

use super::*;
use again::{PAUSES, Pauses};
use node::Announcement;
use subscriber::{Lost, Subscriber};

const LARGEST_BYTES: usize = 1024;
const NOTHING: Lost = Lost { count: 0, if_started: None, if_new: None };

/// A node that sends `messages` to the first who calls, then stops.
fn node_that_sends(messages: Vec<Vec<u8>>) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let node = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        shake_hands(&mut stream, SocketType::Pub).unwrap();
        // The two subscriptions, before anything is sent.
        let mut reader = FrameReader::new(stream, LARGEST_BYTES);
        for _ in 0..2 {
            let frame = reader.next_frame().unwrap().unwrap();
            assert!(Subscription::parse(frame.kind, frame.body).unwrap().is_some());
        }
        for message in messages {
            reader.stream_mut().write_all(&message).unwrap();
        }
    });
    (address, node)
}

fn announcement(topic: &str, hash_byte: u8, counter: u32) -> Vec<u8> {
    encode_message(&[topic.as_bytes(), &[hash_byte; 32], &counter.to_le_bytes()])
}

fn heard_from(messages: Vec<Vec<u8>>) -> (Vec<Announcement>, Result<(), String>) {
    let (address, node) = node_that_sends(messages);
    let mut heard = Vec::new();
    let mut counters = Counters::default();
    let ended = follow(&address, &mut counters, |news| heard.push(news));
    let ended = ended.map_err(|error| error.to_string());
    node.join().unwrap();
    (heard, ended)
}

#[test]
fn passing_blocks_and_transactions_are_heard_until_the_node_stops() {
    let sent = vec![announcement("hashtx", 0xaa, 0), announcement("hashblock", 0xbb, 0)];
    let (heard, ended) = heard_from(sent);
    assert_eq!(ended, Ok(()));
    let block =
        Announcement { topic: "hashblock".to_owned(), hash: "bb".repeat(32), missed: NOTHING };
    assert_eq!((heard.len(), &heard[1]), (2, &block));
}

#[test]
fn breaking_what_is_no_hash_ends_the_connection_with_the_reason() {
    let (_, ended) = heard_from(vec![encode_message(&[b"hashblock", &[1; 31], &[0; 4]])]);
    assert_eq!(ended, Err("a hash of 31 bytes: this is no node".to_owned()));
    let (_, ended) = heard_from(vec![encode_message(&[b"hashblock", &[1; 2_000], &[0; 4]])]);
    assert!(ended.unwrap_err().contains("above the limit of 1024"));
}

#[test]
fn breaking_the_address_of_another_machine_is_refused() {
    let refused = |address| here::reach(&[address]).1.check(address).unwrap_err();
    assert_eq!(refused("127.0.0.1"), "127.0.0.1: give an address and a port, as in 127.0.0.1:7100");
    assert_eq!(
        refused("203.0.113.7:28332"),
        "203.0.113.7:28332: this goes out of the machine, for anybody to read. Take 127.0.0.1, or say \
         --unprotected first"
    );
    assert!(refused("0.0.0.0:28332").contains("goes out of the machine"));
    assert!(refused("a port is missing").starts_with("a port is missing: "));
    let words = ["--unprotected", "203.0.113.7:28332"];
    let (words, reach) = here::reach(&words);
    assert_eq!((words, reach.check(words[0])), (&["203.0.113.7:28332"][..], Ok(words[0])));
}

#[test]
fn breaking_a_wrong_port_does_not_wait_for_ever() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = silent.local_addr().unwrap().to_string();
    let caller = thread::spawn(move || {
        follow(&address, &mut Counters::default(), |_| {}).unwrap_err().to_string()
    });
    let (mut stream, _) = silent.accept().unwrap();
    assert!(!caller.join().unwrap().is_empty());
    let mut greeting = [0; 10];
    stream.read_exact(&mut greeting).unwrap();
}

/// A node that is frozen does not hang up. It answers one question here, then nothing: it is gone at the second one.
#[test]
fn breaking_a_node_that_freezes_is_said_to_be_gone() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let node = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        shake_hands(&mut stream, SocketType::Pub).unwrap();
        let mut reader = FrameReader::new(stream, LARGEST_BYTES);
        let mut questions = 0;
        while let Some(frame) = reader.next_frame().unwrap() {
            let Some(ping) = Ping::parse(frame.kind, frame.body).unwrap() else { continue };
            questions += 1;
            if questions == 1 {
                reader.stream_mut().write_all(&ping.pong()).unwrap();
            }
        }
        questions
    });
    let silence = Duration::from_millis(500);
    let mut subscriber = Subscriber::call(&address, &["hash"], LARGEST_BYTES, silence).unwrap();
    assert_eq!(subscriber.next_message().unwrap_err().to_string(), "it no longer answers");
    drop(subscriber);
    assert_eq!(node.join().unwrap(), 2);
}

#[test]
fn neutral_the_counters_of_two_topics_do_not_mix() {
    let sent = vec![
        announcement("hashtx", 1, 40),
        announcement("hashblock", 2, 7),
        announcement("hashtx", 3, 41),
        announcement("hashblock", 4, 8),
    ];
    assert!(heard_from(sent).0.iter().all(|news| news.missed == NOTHING));
}

#[test]
fn inverse_a_counter_that_starts_again_is_not_a_loss() {
    let sent = vec![announcement("hashtx", 1, u32::MAX), announcement("hashtx", 2, 0)];
    assert_eq!(heard_from(sent).0[1].missed, NOTHING);
}

#[test]
fn derived_announcements_lost_are_counted() {
    let sent = vec![announcement("hashtx", 1, 10), announcement("hashtx", 2, 14)];
    assert_eq!(heard_from(sent).0[1].missed, Lost { count: 3, ..NOTHING });
}

/// The cable was pulled for a while, and the node went on.
#[test]
fn derived_what_was_announced_between_two_calls_is_counted() {
    let mut counters = Counters::default();
    let mut missed = Vec::new();
    for number in [10, 14, 2] {
        let (address, node) = node_that_sends(vec![announcement("hashtx", 1, number)]);
        follow(&address, &mut counters, |news| missed.push(news.missed.count)).unwrap();
        node.join().unwrap();
    }
    // The third one is a node that was started again: it counts from 0, and has said two.
    assert_eq!(missed, [0, 3, 2]);
}

/// A node does not say which start it is. When it hangs up and is back at once, both numbers are given.
#[test]
fn derived_a_node_that_was_away_for_a_moment_leaves_a_doubt() {
    let mut counters = Counters::default();
    let mut missed = Vec::new();
    for number in [2, 3, 10] {
        let (address, node) = node_that_sends(vec![announcement("hashblock", 1, number)]);
        follow(&address, &mut counters, |news| missed.push(news.missed)).unwrap();
        node.join().unwrap();
    }
    let words = missed.iter().map(|missed| missed.in_words("announcement", "missed"));
    let doubt = "3 announcements were missed if it was started meanwhile".to_owned();
    let two_numbers = "6 announcements were missed, or 10 if it was started meanwhile".to_owned();
    assert_eq!(words.collect::<Vec<_>>(), [None, Some(doubt), Some(two_numbers)]);
}

#[test]
fn derived_a_node_that_is_away_is_called_less_and_less() {
    let mut pauses = vec![PAUSES.next(None, Duration::ZERO)];
    for _ in 0..8 {
        pauses.push(PAUSES.next(pauses.last().copied(), Duration::ZERO));
    }
    let pauses: Vec<u64> = pauses.iter().map(Duration::as_secs).collect();
    assert_eq!(pauses, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    let after_a_day = PAUSES.next(Some(PAUSES.longest), Duration::from_secs(86_400));
    assert_eq!(after_a_day, PAUSES.shortest);
}

/// A radio that loses the line every twenty seconds: each call came through, and the next one leaves after a second.
#[test]
fn neutral_a_line_that_is_cut_often_is_called_again_at_once() {
    let twenty_seconds = Duration::from_secs(20);
    assert_eq!(PAUSES.next(Some(Duration::from_secs(1)), twenty_seconds), PAUSES.shortest);
    assert_eq!(PAUSES.next(Some(PAUSES.longest), twenty_seconds), PAUSES.shortest);
}

/// The longest pause is no call that went well: it stays the longest one.
#[test]
fn neutral_a_long_pause_does_not_begin_the_pauses_again() {
    let pauses = Pauses {
        shortest: Duration::from_millis(1),
        longest: Duration::from_millis(16),
        a_good_call: Duration::from_millis(8),
    };
    let (sender, reported) = channel();
    thread::spawn(move || {
        let report = |line| sender.send(line).unwrap_or_default();
        pauses.call_for_ever("node", report, || Err("node: nobody is there".into()))
    });
    let lines: Vec<String> = reported.iter().take(8).collect();
    let line = |seconds| format!("node: nobody is there, calling again in {seconds} s");
    let expected = [0.001, 0.002, 0.004, 0.008, 0.016, 0.016, 0.016, 0.016].map(line);
    assert_eq!(lines, expected);
}
