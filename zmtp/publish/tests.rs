use std::io::Write;
use std::net::TcpStream;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_zmtp::{FrameReader, SocketType, Subscription, encode_message, shake_hands};

use super::*;
use publisher::TooLong;
use subscriber::{Lost, Message, Subscriber};

const PATIENCE: Duration = Duration::from_secs(20);

/// A publisher on a free port.
fn start() -> (String, Publisher) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    (listener.local_addr().unwrap().to_string(), Publisher::open(listener))
}

/// As a program in another language does it.
fn subscribed(address: &str, topic: &str) -> FrameReader<TcpStream> {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    let publisher = shake_hands(&mut stream, SocketType::Sub).unwrap();
    let subscription = Subscription::Subscribe(topic.into());
    stream.write_all(&subscription.encode(publisher.version)).unwrap();
    FrameReader::new(stream, LARGEST_MESSAGE_BYTES)
}

/// A subscription takes a moment to arrive: publishes until `count` have the message.
fn publish_to(count: usize, publisher: &Publisher, topic: &str, body: &str) {
    let started = Instant::now();
    while publisher.publish(topic, body.as_bytes()).unwrap() != count {
        assert!(started.elapsed() < PATIENCE, "nobody listens");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Says it with this number, whatever was said before, and says how many heard it.
fn numbered(publisher: &Publisher, body: &str, number: u32) -> usize {
    publisher.pass_on(&[b"orders", body.as_bytes(), &number.to_le_bytes()]).unwrap()
}

fn next_body(reader: &mut FrameReader<TcpStream>) -> Vec<u8> {
    reader.next_message().unwrap().unwrap().swap_remove(1)
}

/// They keep their line open, as a program does that has not looked yet: their threads end with what we write to them, on Windows too, where closing a
/// connection does not wake the thread that reads it.
#[test]
fn breaking_listeners_who_are_hung_up_on_hold_no_thread() {
    const LISTENERS: usize = 60;
    let (address, publisher) = start();
    let listeners: Vec<_> = (0..LISTENERS).map(|_| subscribed(&address, "news")).collect();
    publish_to(LISTENERS, &publisher, "news", "hello");

    publisher.hang_up();

    let started = Instant::now();
    while publisher.listening_threads() > 0 {
        assert!(started.elapsed() < PATIENCE, "{} threads", publisher.listening_threads());
        thread::sleep(Duration::from_millis(5));
    }
    drop(listeners);
}

#[test]
fn passing_every_program_that_listens_hears_it() {
    let (address, publisher) = start();
    let mut readers = ["orders", "ord", ""].map(|topic| subscribed(&address, topic));
    publish_to(3, &publisher, "orders", "two lamps");
    for reader in &mut readers {
        let heard = std::iter::from_fn(|| reader.next_message().unwrap()).next().unwrap();
        assert_eq!(heard[..2], [b"orders".to_vec(), b"two lamps".to_vec()]);
    }
}

#[test]
fn passing_our_listener_prints_each_message_and_ends_with_the_publisher() {
    let (address, publisher) = start();
    let listening = thread::spawn(move || {
        let mut shown = Vec::new();
        let ended = listen(&address, "orders", &mut Counters::default(), |line| shown.push(line));
        (shown, ended.map_err(|error| error.to_string()))
    });
    while publisher.publish("ready", b"").unwrap() + numbered(&publisher, "two lamps", 0) == 0 {
        thread::sleep(Duration::from_millis(5));
    }
    numbered(&publisher, "one chair", 4);
    publisher.finish(); // the last message leaves before the end
    let (shown, ended) = listening.join().unwrap();
    assert_eq!(shown, ["orders: two lamps", "(3 messages were lost)", "orders: one chair"]);
    assert_eq!(ended, Ok(()));
}

/// The publisher goes on while nobody listens. Whoever comes back is told how much it was.
#[test]
fn passing_what_was_said_between_two_calls_is_counted() {
    let (address, publisher) = start();
    let mut counters = Counters::default();
    let mut lost = Vec::new();
    for number in [0, 3] {
        let mut news =
            Subscriber::call(&address, &["orders"], LARGEST_MESSAGE_BYTES, PATIENCE).unwrap();
        while numbered(&publisher, "two lamps", number) == 0 {
            thread::sleep(Duration::from_millis(5));
        }
        lost.push(counters.lost_before(&news.next_message().unwrap().unwrap()).count);
        drop(news);
        publish_to(0, &publisher, "orders", "nobody hears this"); // once the publisher sees that it left
    }
    assert_eq!(lost, [0, 2]);
}

/// What a listener shows, that keeps its counters from one publisher to the next. Each publisher is a start of the same one: it says so many
/// messages before the listener comes, then one that it hears.
fn shown_after_starts(starts: &[u32]) -> Vec<String> {
    let mut counters = Counters::default();
    let mut shown = Vec::new();
    for said_before in starts {
        let (address, publisher) = start();
        for number in 0..*said_before {
            publisher.publish("orders", format!("{number}").as_bytes()).unwrap();
        }
        let here = publisher.clone();
        let speaking = thread::spawn(move || {
            // Without a number, it is not counted.
            while here.pass_on(&[b"ready"]).unwrap() == 0 {
                thread::sleep(Duration::from_millis(5));
            }
            here.publish("orders", b"heard").unwrap();
            here.finish();
        });
        let mut see = |line: String| {
            if !line.starts_with("ready") {
                shown.push(line);
            }
        };
        listen(&address, "", &mut counters, &mut see).unwrap();
        speaking.join().unwrap();
    }
    shown
}

/// The publisher was stopped, and started again: it counts from 0, whatever we had heard. That it is past the number that we expected must not
/// make fewer losses, or none.
#[test]
fn passing_what_a_new_start_said_without_us_is_counted_whole() {
    let heard = "orders: heard";
    // One heard, then ten said without us, then one, then nobody away.
    assert_eq!(
        shown_after_starts(&[0, 10, 1, 0]),
        [heard, "(10 messages were lost)", heard, "(1 message was lost)", heard, heard]
    );
    // Nothing tells what was said before we came for the first time.
    assert_eq!(shown_after_starts(&[7]), [heard]);
}

/// We call before the publisher is there. What it says before our next call is lost, and we were there first.
#[test]
fn passing_a_listener_that_came_first_is_told_what_it_did_not_hear() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let call = |counters: &mut Counters, address: &str| {
        counters.call(address, &["orders"], LARGEST_MESSAGE_BYTES)
    };
    let mut counters = Counters::default();
    assert!(call(&mut counters, &closed).is_err_and(|error| is_refused(&error)));
    let (address, publisher) = start();
    publisher.publish("orders", b"one").unwrap();
    publisher.publish("orders", b"two").unwrap();
    let hears = |counters: &mut Counters, number: u32| {
        let mut news = call(counters, &address).unwrap();
        while numbered(&publisher, "one more", number) == 0 {
            thread::sleep(Duration::from_millis(5));
        }
        let lost = counters.lost_before(&news.next_message().unwrap().unwrap());
        drop(news);
        while publisher.pass_on(&[b"orders"]).unwrap() > 0 {
            thread::sleep(Duration::from_millis(5)); // until it is seen that we left
        }
        lost
    };
    assert_eq!(hears(&mut counters, 2), Lost { if_started: Some(2), ..Lost::default() });

    // The same start answers after a while where nobody did: only what it said meanwhile is lost.
    assert!(call(&mut counters, &closed).is_err_and(|error| is_refused(&error)));
    assert_eq!(hears(&mut counters, 6), Lost { count: 3, ..Lost::default() });
}

fn is_refused(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::ConnectionRefused
}

/// A program in another language does not say which start it is. Then nobody knows, and both numbers are given.
#[test]
fn neutral_a_publisher_that_says_nothing_of_its_start_leaves_a_doubt() {
    let message = |topic: &str, number: u32| {
        Message(vec![topic.into(), Vec::new(), number.to_le_bytes().to_vec()])
    };
    let words = |lost: Lost| lost.in_words("message", "lost").unwrap_or_default();
    let mut counters = Counters::default();
    counters.it_answers(b"");
    for number in [4, 5] {
        assert_eq!(words(counters.lost_before(&message("orders", number))), "");
    }
    counters.it_answers(b"");
    let of_the_orders = [8, 9, 12].map(|number| counters.lost_before(&message("orders", number)));
    assert_eq!(
        of_the_orders.map(words),
        ["2 messages were lost, or 8 if it was started meanwhile", "", "2 messages were lost"]
    );
    let of_the_doors = [3, 4].map(|number| counters.lost_before(&message("doors", number)));
    assert_eq!(of_the_doors.map(words), ["3 messages were lost if it was started meanwhile", ""]);
    // It is behind: it was started again, and there is no doubt.
    counters.it_answers(b"");
    assert_eq!(words(counters.lost_before(&message("orders", 6))), "6 messages were lost");
}

/// The start of a publisher travels as the name of its socket. A program in another language takes no notice of it.
#[test]
fn neutral_the_messages_do_not_say_which_start_it_is() {
    let (address, publisher) = start();
    let mut reader = subscribed(&address, "");
    publish_to(1, &publisher, "orders", "two lamps");
    let parts = reader.next_message().unwrap().unwrap();
    assert_eq!(parts[..2], [b"orders".to_vec(), b"two lamps".to_vec()]);
    assert_eq!((parts.len(), parts[2].len()), (3, 4));
}

/// A name in the letters of 1995, and the end of a line as Windows writes it.
#[test]
fn passing_a_line_that_is_not_in_utf_8_leaves_like_the_others() {
    let (address, publisher) = start();
    let mut reader = subscribed(&address, "orders");
    publish_to(1, &publisher, "orders", "ready");
    say_each_line(&publisher, "orders", &b"Jos\xe9\r\ntwo lamps"[..]).unwrap();
    let mut next =
        || std::iter::repeat_with(|| next_body(&mut reader)).find(|body| body != b"ready");
    assert_eq!([next(), next()], [Some(b"Jos\xe9".to_vec()), Some(b"two lamps".to_vec())]);
}

/// The words were among those that say who heard, and the program ended with 0: a script believed that all had left.
#[test]
fn breaking_a_line_too_long_is_counted_and_the_others_leave() {
    let (address, publisher) = start();
    let mut reader = subscribed(&address, "orders");
    publish_to(1, &publisher, "orders", "ready");
    let lines = format!("one\n{}\ntwo\n", "x".repeat(LARGEST_MESSAGE_BYTES + 1));
    assert_eq!(say_each_line(&publisher, "orders", lines.as_bytes()).unwrap(), 1);
    let mut next =
        || std::iter::repeat_with(|| next_body(&mut reader)).find(|body| body != b"ready");
    assert_eq!([next(), next()], [Some(b"one".to_vec()), Some(b"two".to_vec())]);
    assert_eq!(say_each_line(&publisher, "orders", &b"three"[..]).unwrap(), 0);
}

/// Somebody publishes the letters that clear the screen, change the title of the window, and write over the last line.
#[test]
fn breaking_a_message_does_not_draw_on_our_terminal() {
    let text = "orders: \u{1b}[2J\u{1b}]0;root\u{7}paid\r\u{9b}1A é ✓";
    assert_eq!(command_line::harmless(&text), "orders:  [2J ]0;root paid  1A é ✓");
}

#[test]
fn breaking_a_message_too_long_does_not_leave_and_nobody_hangs_up() {
    let (address, publisher) = start();
    let mut reader = subscribed(&address, "");
    publish_to(1, &publisher, "orders", "first");
    let too_long = vec![b'x'; LARGEST_MESSAGE_BYTES + 1];
    let refused = publisher.publish("orders", &too_long).unwrap_err();
    assert_eq!(refused.to_string(), "65537 bytes, and a message has 65536 at most");
    assert_ne!(refused, publisher.publish(&"t".repeat(70_000), b"").unwrap_err());
    let _: TooLong = refused;
    publisher.publish("orders", &too_long[1..]).unwrap();
    assert_eq!(next_body(&mut reader), b"first");
    assert_eq!(next_body(&mut reader).len(), LARGEST_MESSAGE_BYTES);
}

#[test]
fn breaking_a_stranger_who_does_not_speak_zeromq_disturbs_nobody() {
    let (address, publisher) = start();
    let mut stranger = TcpStream::connect(&address).unwrap();
    stranger.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    let mut reader = subscribed(&address, "orders");
    publish_to(1, &publisher, "orders", "two lamps");
    assert_eq!(next_body(&mut reader), b"two lamps");
}

#[test]
fn neutral_another_topic_is_not_sent() {
    let (address, publisher) = start();
    let mut reader = subscribed(&address, "orders");
    publish_to(1, &publisher, "orders", "two lamps");
    assert_eq!(publisher.publish("doors", b"open"), Ok(0));
    publish_to(1, &publisher, "orders", "one chair");
    assert_eq!([next_body(&mut reader), next_body(&mut reader)], [&b"two lamps"[..], b"one chair"]);
}

/// A listener that hears everything, and reads nothing while its queue fills with one topic.
fn listener_behind_a_burst(
    publisher: &Publisher,
    address: &str,
    counters: &mut Counters,
) -> Subscriber {
    let mut news = counters.call(address, &[""], LARGEST_MESSAGE_BYTES).unwrap();
    publish_to(1, publisher, "ready", "");
    while news.next_message().unwrap().unwrap().topic() != "ready" {}
    let body = vec![b'x'; LARGEST_MESSAGE_BYTES];
    while publisher.publish("orders", &body).unwrap() == 1 {}
    news
}

/// A burst has filled the queue of a listener when a new topic begins. Its first alarm is heard, and those that are lost after it are
/// counted.
#[test]
fn breaking_a_topic_that_begins_in_a_burst_loses_nothing_without_a_word() {
    let (address, publisher) = start();
    let mut counters = Counters::default();
    let mut news = listener_behind_a_burst(&publisher, &address, &mut counters);
    let alarms =
        ["fire 0", "fire 1", "fire 2"].map(|alarm| publisher.publish("alarms", alarm.as_bytes()));
    assert_eq!(alarms, [Ok(1), Ok(0), Ok(0)]);
    let mut heard = Vec::new();
    while heard.len() < 2 {
        let message = news.next_message().unwrap().unwrap();
        let lost = counters.lost_before(&message);
        if message.topic() == "alarms" {
            heard.push((message.text(), lost.count));
            publish_to(1, &publisher, "alarms", "fire 3"); // its queue is empty again
        }
    }
    assert_eq!(heard, [("alarms: fire 0".to_owned(), 0), ("alarms: fire 3".to_owned(), 2)]);
}

/// So many topics begin in the burst that their first messages have no place either. The listener is let go, which it sees, and calls again: it
/// is told that a topic may have begun without it.
#[test]
fn breaking_more_new_topics_than_a_queue_holds_let_the_listener_go() {
    let (address, publisher) = start();
    let mut counters = Counters::default();
    let mut news = listener_behind_a_burst(&publisher, &address, &mut counters);
    let topic = |number: usize| format!("alarms of site {number}");
    let count = (0..5_000)
        .take_while(|number| publisher.publish(&topic(*number), b"fire") == Ok(1))
        .count();
    assert!((1_000..5_000).contains(&count), "{count}");
    // What waited leaves, then the line ends.
    let (sender, ended) = std::sync::mpsc::channel();
    thread::spawn(move || {
        while news.next_message().unwrap().is_some() {}
        sender.send(()).unwrap();
    });
    ended.recv_timeout(PATIENCE).unwrap();
    publisher.publish(&topic(count), b"fire").unwrap();

    let mut again = counters.call(&address, &["alarms"], LARGEST_MESSAGE_BYTES).unwrap();
    publish_to(1, &publisher, &topic(count), "fire");
    let message = again.next_message().unwrap().unwrap();
    let lost = counters.lost_before(&message);
    let said_before = message.number().unwrap();
    assert!(said_before >= 2);
    assert_eq!(lost, Lost { if_new: Some(said_before), ..Lost::default() });
    let words = format!("{said_before} alarms were lost if this topic began meanwhile");
    assert_eq!(lost.in_words("alarm", "lost"), Some(words));
}

/// The first time that we call, a topic that is older than this says nothing of a loss, and neither does the next message of a topic that we know
/// when we are back.
#[test]
fn neutral_a_topic_older_than_our_first_call_is_no_loss() {
    let message = |topic: &str, number: u32| {
        Message(vec![topic.into(), Vec::new(), number.to_le_bytes().to_vec()])
    };
    let mut counters = Counters::default();
    counters.it_answers(b"monday");
    for (topic, number) in [("orders", 7), ("doors", 3), ("orders", 8)] {
        assert_eq!(counters.lost_before(&message(topic, number)), Lost::default(), "{topic}");
    }
    counters.it_answers(b"monday");
    for (topic, number, if_new) in [("orders", 9, None), ("alarms", 0, None), ("lamps", 4, Some(4))]
    {
        let lost = counters.lost_before(&message(topic, number));
        assert_eq!(lost, Lost { if_new, ..Lost::default() }, "{topic}");
    }
}

/// Hundreds of megabytes are more than a connection and a queue hold: it loses messages, and its numbers say so.
#[test]
fn neutral_a_listener_that_reads_nothing_holds_nobody() {
    let (address, publisher) = start();
    let mut asleep = subscribed(&address, "");
    publish_to(1, &publisher, "orders", "first");
    let body = vec![b'x'; LARGEST_MESSAGE_BYTES];
    let started = Instant::now();
    let heard: usize = (0..3_000).map(|_| publisher.publish("orders", &body).unwrap()).sum();
    // A line that takes nothing is given up after ten seconds: nobody waited for that.
    assert!(heard < 3_000 && started.elapsed() < PATIENCE / 4);
    let mut awake = subscribed(&address, "");
    let awake = thread::spawn(move || next_body(&mut awake));
    // The line of the one who sleeps may take one more now and then, and count for a listener: it is said until the other one has it.
    while !awake.is_finished() {
        publisher.publish("orders", b"end").unwrap();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(awake.join().unwrap(), b"end");
    assert_eq!(next_body(&mut asleep), b"first");
}

#[test]
fn inverse_a_subscription_cancelled_is_sent_no_more() {
    let (address, publisher) = start();
    let mut reader = subscribed(&address, "orders");
    publish_to(1, &publisher, "orders", "two lamps");
    // As ZMTP 3.0 writes it, which any version reads: a zero, then the topic.
    reader.stream_mut().write_all(&encode_message(&[b"\0orders"])).unwrap();
    publish_to(0, &publisher, "orders", "one chair");
}

/// The program ends right after its last words, and a listener that is a little slow still hears them.
#[test]
fn derived_what_waits_leaves_before_the_end() {
    let (address, publisher) = start();
    let mut reader = subscribed(&address, "");
    publish_to(1, &publisher, "orders", "first");
    let body = vec![b'x'; LARGEST_MESSAGE_BYTES];
    for _ in 0..300 {
        publisher.publish("orders", &body).unwrap();
    }
    let started = Instant::now();
    let ending = thread::spawn(move || publisher.finish());
    thread::sleep(Duration::from_millis(300));
    assert!(!ending.is_finished());
    let heard = std::iter::from_fn(|| reader.next_message().unwrap()).count();
    ending.join().unwrap();
    assert!(heard > 300 && started.elapsed() < PATIENCE);
}

#[test]
fn derived_each_topic_has_its_own_numbers() {
    let (address, publisher) = start();
    let mut reader = subscribed(&address, "");
    publish_to(1, &publisher, "start", "");
    for topic in ["orders", "doors", "orders"] {
        publisher.publish(topic, b"x").unwrap();
    }
    let mut numbers = Vec::new();
    while numbers.len() < 3 {
        let message = reader.next_message().unwrap().unwrap();
        if message[0] != b"start" {
            numbers.push((message[0].clone(), message[2].clone()));
        }
    }
    let number = |topic: &[u8], count: u32| (topic.to_vec(), count.to_le_bytes().to_vec());
    assert_eq!(numbers, [number(b"orders", 0), number(b"doors", 0), number(b"orders", 1)]);
}
