use std::io::Write;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_zmtp::{SocketType, encode_message, shake_hands, shake_hands_as};

use super::*;
use intruder::shares::own_share_of;
use intruder::{Intruder, Moment, Reports, Stage, at_each_moment, one_line_too_many};
use link::Line;
use recent::{Place, Recent};
use subscriber::{Counters, Lost, Message, Subscriber};

const PATIENCE: Duration = Duration::from_secs(20);
const SHORT_SILENCE: Duration = Duration::from_secs(1);

fn line(report: link::Report) -> Line {
    Line { longest_silence: SHORT_SILENCE, ..carry::line(report) }
}

fn quiet() -> Line {
    line(Arc::new(|_| {}))
}

/// A publisher with `give` beside it, and what it reports.
struct Shop {
    stage: Stage,
    publisher: Publisher,
    publisher_address: String,
    address: String,
    reports: Reports,
}

fn shop(machines: &[&str]) -> Shop {
    let stage = Stage::with_keys_of(machines).unwrap();
    let (report, reports) = Reports::new();
    let [door, carry_door] = [0, 1].map(|_| TcpListener::bind("127.0.0.1:0").unwrap());
    let address = carry_door.local_addr().unwrap().to_string();
    let publisher_address = door.local_addr().unwrap().to_string();
    let publisher = Publisher::open(door);
    give_beside(&publisher_address, (carry_door, stage.keys()), report);
    Shop { stage, publisher, publisher_address, address, reports }
}

fn give_beside(publisher: &str, (door, keys): (TcpListener, PathBuf), report: link::Report) {
    let publisher = publisher.to_owned();
    thread::spawn(move || carry::give(&line(report), &door, &keys, &publisher).map_err(|_| ()));
}

/// The other machine, that calls again when the line ends, and a program that listens there.
fn machine(key: PathBuf, address: impl Into<String>, topic: &'static str) -> Receiver<Message> {
    let address = Arc::new(Mutex::new(address.into()));
    machine_that_calls(key, address, topic)
}

fn machine_that_calls(
    key: PathBuf,
    address: Arc<Mutex<String>>,
    topic: &'static str,
) -> Receiver<Message> {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let own_address = door.local_addr().unwrap().to_string();
    let publisher = Publisher::open_as(door, b"");
    let mut listener = Subscriber::call(&own_address, &[""], 1 << 20, PATIENCE).unwrap();
    // Its request takes a moment to arrive.
    wait_until(|| publisher.pass_on(&[b"ready"]).unwrap() > 0);
    thread::spawn(move || {
        let mut followed = carry::Followed::default();
        while key.exists() {
            let address = address.lock().unwrap().clone();
            let _the_line_ended =
                carry::take(&quiet(), &address, &key, topic, &mut followed, &publisher);
            thread::sleep(Duration::from_millis(20));
        }
    });
    let (sender, heard) = channel();
    thread::spawn(move || {
        while let Ok(Some(message)) = listener.next_message() {
            if message.topic() != "ready" && sender.send(message).is_err() {
                return;
            }
        }
    });
    heard
}

fn wait_until(is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < PATIENCE, "it does not come");
        thread::sleep(Duration::from_millis(5));
    }
}

fn next(listener: &Receiver<Message>) -> Message {
    listener.recv_timeout(PATIENCE).unwrap()
}

/// The machine hears what is said from the moment that it comes.
fn wait_for(listener: &Receiver<Message>, publisher: &Publisher, topic: &str) {
    let started = Instant::now();
    while listener.recv_timeout(Duration::from_millis(20)).is_err() {
        assert!(started.elapsed() < PATIENCE, "it does not come");
        publisher.publish(topic, b"start").unwrap();
    }
    publisher.publish(topic, b"go").unwrap();
    while next(listener).body() != b"go" {}
}

#[test]
fn passing_a_program_of_another_machine_hears_the_publisher() {
    let shop = shop(&["workshop"]);
    let listener = machine(shop.stage.key_of("workshop"), &shop.address, "");
    wait_for(&listener, &shop.publisher, "orders");
    shop.publisher.publish("orders", b"two lamps").unwrap();
    assert_eq!(next(&listener).text(), "orders: two lamps");
}

/// A message of one part, one of four: any program hears what the publisher says, as it says it.
#[test]
fn passing_the_messages_of_any_publisher_go_on_as_they_are() {
    let shop = shop(&["workshop"]);
    let listener = machine(shop.stage.key_of("workshop"), &shop.address, "");
    wait_for(&listener, &shop.publisher, "orders");
    for message in [&[&b"orders 2 lamps"[..]][..], &[b"orders", b"2", b"", b"lamps", &[0xff, 0]]] {
        shop.publisher.pass_on(message).unwrap();
        assert_eq!(next(&listener).0, message);
    }
}

/// The whole demonstration, that the page shows.
#[test]
fn breaking_somebody_on_the_cable_reads_nothing_and_changes_nothing() {
    let changed = "a message was changed on the way, or is not from the other end";
    assert_eq!(
        demo::play().unwrap(),
        [
            "the workshop hears orders: two lamps",
            "somebody holds the cable, and looks for \"lamps\": nothing",
            &format!("they change a message: the line ends, {changed}"),
            "they send one twice: the line ends, a message came twice",
            "they take one away: the line ends, a message was taken on the way",
            &format!("they send one of their own: the line ends, {changed}"),
            "they call with a key of their own: not let in, this is not the key of workshop",
            "the workshop called again each time, and hears orders: one chair, orders: a table, orders: a bed, orders: a sofa",
        ]
    );
}

/// Somebody strikes at each moment: the workshop hears each order once, in its place.
#[test]
fn breaking_no_moment_is_good_to_take_an_order_away() {
    let story = |moment: Moment| {
        let shop = shop(&["workshop"]);
        let server = shop.address.parse().unwrap();
        let intruder = Intruder::who_waits_for(server, moment).unwrap();
        let listener = machine(shop.stage.key_of("workshop"), &intruder.address, "orders");
        wait_for(&listener, &shop.publisher, "orders");
        let orders: Vec<String> = (0..8).map(|number| format!("order {number}")).collect();
        for order in &orders {
            shop.publisher.publish("orders", order.as_bytes()).unwrap();
        }
        let heard: Vec<String> = orders
            .iter()
            .map(|_| String::from_utf8_lossy(next(&listener).body()).into_owned())
            .collect();
        assert_eq!(heard, orders, "{moment:?}");
        let one_more = listener.recv_timeout(Duration::from_millis(50));
        assert_eq!(one_more, Err(RecvTimeoutError::Timeout), "{moment:?}");
    };
    at_each_moment(20, story);
}

#[test]
fn breaking_a_machine_that_asks_for_nothing_is_told_so() {
    let shop = shop(&["workshop"]);
    let mut link = quiet().call(&shop.address, &shop.stage.key_of("workshop")).unwrap();
    link.say(&[b"two", b"parts"]).unwrap();
    let reason = "it did not say which topics it wants";
    assert_eq!(link.hear().unwrap_err().to_string(), format!("the other end says no: {reason}"));
    let reported = shop.reports.next_with("workshop").unwrap();
    assert_eq!(reported, format!("workshop is gone: {reason}"));
}

/// Seventeen machines under one key: the last one takes the place of the first, and does not wait long for it.
#[test]
fn derived_a_machine_too_many_takes_the_place_of_the_oldest_one() {
    if own_share_of(1).is_none() {
        return;
    }
    let shop = shop(&["workshop"]);
    let ask_for_all = |machine: &link::Link| machine.say(&[b"", b"", &[0; 8]]);
    let key = shop.stage.key_of("workshop");
    let took = one_line_too_many(&quiet(), &shop.address, &key, ask_for_all);
    assert!(took.as_ref().is_ok_and(|took| *took < Duration::from_secs(3)), "{took:?}");
}

/// One film among the orders: it is left out, its number is missing, and nothing else is held back.
#[test]
fn breaking_a_message_too_long_holds_nobody() {
    let stage = Stage::with_keys_of(&["workshop"]).unwrap();
    let [door, carry_door] = [0, 1].map(|_| TcpListener::bind("127.0.0.1:0").unwrap());
    let address = carry_door.local_addr().unwrap().to_string();
    let (report, reports) = Reports::new();
    give_beside(&door.local_addr().unwrap().to_string(), (carry_door, stage.keys()), report);
    // A publisher that allows more than ours.
    let (mut stream, _) = door.accept().unwrap();
    shake_hands(&mut stream, SocketType::Pub).unwrap();
    let listener = machine(stage.key_of("workshop"), address, "orders");
    let film = vec![7; 100_000];
    let mut number = 0_u32;
    let mut say = |body: &[u8]| {
        stream.write_all(&encode_message(&[b"orders", body, &number.to_le_bytes()])).unwrap();
        number += 1;
    };
    let mut counters = Counters::default();
    while let Err(_not_yet) = listener.recv_timeout(Duration::from_millis(20)) {
        say(b"start");
    }
    for body in [&b"two lamps"[..], &film, b"one chair"] {
        say(body);
    }
    let mut heard = vec![next(&listener)];
    while heard.last().is_some_and(|message| message.body() != b"one chair") {
        heard.push(next(&listener));
    }
    let lost: Vec<u32> = heard.iter().map(|message| counters.lost_before(message).count).collect();
    assert_eq!(heard[heard.len() - 2].body(), b"two lamps");
    assert_eq!((lost.iter().sum::<u32>(), lost.last()), (1, Some(&1)));
    let reported = reports.next_with("orders").unwrap();
    assert_eq!(reported, "orders: a message of 100010 bytes is too long to be carried");
}

#[test]
fn neutral_each_machine_gets_the_topics_that_it_wants() {
    let shop = shop(&["workshop", "door"]);
    let workshop = machine(shop.stage.key_of("workshop"), &shop.address, "orders");
    let door = machine(shop.stage.key_of("door"), &shop.address, "doors");
    wait_for(&workshop, &shop.publisher, "orders");
    wait_for(&door, &shop.publisher, "doors");
    shop.publisher.publish("orders", b"two lamps").unwrap();
    shop.publisher.publish("doors", b"open").unwrap();
    assert_eq!(next(&workshop).text(), "orders: two lamps");
    assert_eq!(next(&door).text(), "doors: open");
}

/// `give` is stopped for a while, and the publisher goes on: nobody has what it said then. Whoever listens on the other machine sees in the
/// numbers how much it was.
#[test]
fn inverse_what_nobody_carried_is_counted_by_who_listens() {
    let first = shop(&["workshop"]);
    let key = first.stage.file("workshop.key");
    std::fs::copy(first.stage.key_of("workshop"), &key).unwrap();
    let address = Arc::new(Mutex::new(first.address.clone()));
    let listener = machine_that_calls(key.clone(), Arc::clone(&address), "orders");
    wait_for(&listener, &first.publisher, "orders");
    let mut counters = Counters::default();
    first.publisher.publish("orders", b"heard").unwrap();
    counters.lost_before(&next(&listener));

    // The first one no longer lets it in, and the second one is not there yet.
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    *address.lock().unwrap() = door.local_addr().unwrap().to_string();
    std::fs::remove_file(first.stage.key_of("workshop")).unwrap();
    first.reports.next_with("was taken away").unwrap();
    for order in ["lost", "lost too"] {
        first.publisher.publish("orders", order.as_bytes()).unwrap();
    }
    let keys = first.stage.file("other-keys");
    std::fs::create_dir(&keys).unwrap();
    std::fs::copy(&key, keys.join("workshop.key")).unwrap();
    let (report, reports) = Reports::new();
    give_beside(&first.publisher_address, (door, keys), report);
    reports.next_with("waiting").unwrap();
    until_heard_by(2, &first.publisher);
    let message = next(&listener);
    assert_eq!((message.body(), counters.lost_before(&message).count), (&b"both hear it"[..], 2));
}

/// A program on the machine of the workshop, that calls its own `take` again when it hangs up, and gives what it heard with what was lost.
fn program_that_counts(address: String) -> Receiver<(String, Lost)> {
    let (sender, heard) = channel();
    thread::spawn(move || {
        let mut counters = Counters::default();
        loop {
            if let Ok(mut news) = counters.call(&address, &["orders"], 1 << 20) {
                while let Ok(Some(message)) = news.next_message() {
                    let lost = counters.lost_before(&message);
                    if sender.send((message.text(), lost)).is_err() {
                        return;
                    }
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
    heard
}

/// The publisher is started again, and says more than we had heard before `give` is back. Whoever listens in the workshop is told how many are
/// lost, as if they were beside it, and hears each of the others once.
#[test]
fn inverse_a_publisher_that_was_started_again_is_seen_from_the_other_machine() {
    let in_doubt = |lost, since| Lost { count: lost, if_started: Some(since), if_new: None };
    let sure = |_, since| Lost { count: since, ..Lost::default() };
    after_a_new_start([b"monday", b"tuesday"], sure);
    // Of a publisher that does not say which start it is, nobody knows.
    after_a_new_start([b"", b""], in_doubt);
}

fn after_a_new_start(starts: [&[u8]; 2], expected: impl Fn(u32, u32) -> Lost) {
    let stage = Stage::with_keys_of(&["workshop"]).unwrap();
    let [door, carry_door, own_door] = [(); 3].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
    let [address, carry_address, own_address] =
        [&door, &carry_door, &own_door].map(|door| door.local_addr().unwrap().to_string());
    give_beside(&address, (carry_door, stage.keys()), Arc::new(|_| {}));
    let mut publisher = answers_as(&door, starts[0]);
    let workshop = Publisher::open_as(own_door, b"");
    let key = stage.key_of("workshop");
    thread::spawn(move || {
        let mut followed = carry::Followed::default();
        while key.exists() {
            let _the_line_ended =
                carry::take(&quiet(), &carry_address, &key, "", &mut followed, &workshop);
        }
    });
    // `take` knows the publisher once somebody has heard something.
    let mut first = Subscriber::call(&own_address, &["orders"], 1 << 20, PATIENCE).unwrap();
    let hearing = thread::spawn(move || first.next_message().unwrap().unwrap());
    let mut number = 0;
    let mut say_until = |is_so: &dyn Fn() -> bool| {
        while !is_so() {
            say(&mut publisher, "first", number);
            number += 1;
            thread::sleep(Duration::from_millis(20));
        }
    };
    say_until(&|| hearing.is_finished());
    let heard = program_that_counts(own_address);
    say_until(&|| heard.try_recv().is_ok());
    say(&mut publisher, "last", number);
    while heard.recv_timeout(PATIENCE).unwrap().0 != "orders: last" {}

    drop(publisher);
    let since = number + 1 + 5;
    let mut publisher = answers_as(&door, starts[1]);
    say(&mut publisher, "chair", since);
    say(&mut publisher, "table", since + 1);
    let next = || heard.recv_timeout(PATIENCE).unwrap();
    assert_eq!(next(), ("orders: chair".to_owned(), expected(5, since)));
    assert_eq!(next(), ("orders: table".to_owned(), Lost::default()));
}

/// The publisher, for `give` that calls it.
fn answers_as(door: &TcpListener, start: &[u8]) -> TcpStream {
    let (mut stream, _) = door.accept().unwrap();
    shake_hands_as(&mut stream, SocketType::Pub, start).unwrap();
    stream
}

fn say(publisher: &mut TcpStream, order: &str, number: u32) {
    let parts = [&b"orders"[..], order.as_bytes(), &number.to_le_bytes()];
    publisher.write_all(&encode_message(&parts)).unwrap();
}

/// Says it once both `give` listen.
fn until_heard_by(count: usize, publisher: &Publisher) {
    wait_until(|| publisher.publish("nothing", b"").unwrap() >= count);
    publisher.publish("orders", b"both hear it").unwrap();
}

/// The publisher itself was started again, and counts from 0.
#[test]
fn derived_numbers_that_begin_again_are_no_flood_of_losses() {
    let mut counters = Counters::default();
    let mut lost = |number: u32| {
        let message = Message(vec![b"orders".to_vec(), Vec::new(), number.to_le_bytes().to_vec()]);
        counters.lost_before(&message).count
    };
    assert_eq!([7, 8, 10, 0, 1, 5, 2].map(&mut lost), [0, 0, 1, 0, 0, 3, 2]);
    assert_eq!([u32::MAX, 0, 1].map(&mut lost)[1..], [0, 0]);
}

/// Whoever knew this program before it was started again gets all that this start has.
#[test]
fn derived_a_place_is_true_for_one_start() {
    let recent = Recent::new(1_000).unwrap();
    for thing in 0..5 {
        recent.add(thing, 0);
    }
    let now = recent.place_after(&Place::default());
    assert_eq!((now.next, recent.next(now.next, Duration::ZERO)), (5, None));
    let known = Place { next: 3, ..now.clone() };
    assert_eq!(recent.next(recent.place_after(&known).next, Duration::ZERO), Some((3, 3)));
    let of_another_start = Place { start: b"monday".to_vec(), next: 700 };
    assert_eq!(recent.place_after(&of_another_start), Place { next: 0, ..now });
    // Ten of them are a thousand bytes: the first ones are gone, and the number says so.
    for thing in 5..20 {
        recent.add(thing, 0);
    }
    assert_eq!(recent.next(0, Duration::ZERO), Some((10, 10)));
}
