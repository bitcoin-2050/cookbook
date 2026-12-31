use std::io;
use std::time::Instant;

use bitcoin2050_private_line::{CallError, Person};
use bitcoin2050_zstd::stream::{encode_all, write::Encoder};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};

use super::*;
use demonstration::{Market, can_be_opened};
use test_folder::refusal;

#[path = "../shared/test_folder.rs"]
mod test_folder;

/// A server and a follower, in a call.
fn both_ends() -> (KnownPeer, KnownPeer) {
    let market = Market::open().unwrap();
    let (server_key, follower_key) =
        (market.keys("other").unwrap(), market.follower("ana").unwrap());
    let server = Person { name: "server".to_owned(), key: *server_key.own_key().public_key() };
    let door = Door::new(
        PURPOSE,
        OwnKey::from_file(market.secret("other")).unwrap(),
        PeopleInFolder::new(market.followers()).unwrap(),
    );
    let door = door.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let follower = thread::spawn(move || follower_key.call(&address, &server).unwrap());
    let (caller, _) = listener.accept().unwrap();
    (door.let_in(caller).unwrap(), follower.join().unwrap())
}

fn followed() -> (PriceSender, Follower) {
    let (server, follower) = both_ends();
    (PriceSender::new(server).unwrap(), Follower::new(follower).unwrap())
}

#[test]
fn passing_each_message_arrives_as_soon_as_it_is_sent() {
    let (mut sender, mut follower) = followed();
    for tick in 0..50 {
        sender.send(&trades_of(tick)).unwrap();
        // It would wait for ever for a message left in the encoder.
        for trade in trades_of(tick) {
            assert_eq!(follower.next_message().unwrap().unwrap(), trade);
        }
    }
    // Each end waits for the goodbye of the other.
    let closes = thread::spawn(move || sender.close().map_err(|error| error.to_string()));
    assert_eq!(follower.next_message().unwrap(), None);
    assert_eq!(follower.next_message().unwrap(), None);
    closes.join().unwrap().unwrap();
}

#[test]
fn breaking_a_line_that_is_cut_is_not_taken_for_the_end() {
    let (mut sender, mut follower) = followed();
    sender.send(&["the first".to_owned()]).unwrap();
    drop(sender);
    assert_eq!(follower.next_message().unwrap().unwrap(), "the first");
    let error = follower.next_message().unwrap_err();
    let reason = error.get_ref().and_then(|reason| reason.downcast_ref::<CallError>());
    let is_a_cut = |reason: &CallError| reason.is_a_cut();
    assert!(reason.is_some_and(is_a_cut), "{error}");
}

#[test]
fn breaking_only_followers_whose_key_is_known_are_let_in() {
    let market = Market::open().unwrap();
    let (ana, stranger) = (market.follower("ana").unwrap(), market.keys("stranger").unwrap());
    assert_eq!(market.follows(market.address, &ana), "10000 trades came");
    let refused = CallError::Refused.to_string();
    assert_eq!(market.follows(market.address, &stranger), refused);
    std::fs::remove_file(market.followers().join("ana.public")).unwrap();
    assert_eq!(market.follows(market.address, &ana), refused);
}

/// Ana's program called again each time that it failed, and never hung up: after 256 calls, nobody else came in.
#[test]
fn breaking_one_follower_does_not_take_the_places_of_the_others() {
    let market = Market::open().unwrap();
    let (server_key, ana, ben) = (
        market.keys("other").unwrap(),
        market.follower("ana").unwrap(),
        market.follower("ben").unwrap(),
    );
    let server = Person { name: "server".to_owned(), key: *server_key.own_key().public_key() };
    let followers = PeopleInFolder::new(market.followers()).unwrap();
    let door =
        Door::new(PURPOSE, OwnKey::from_file(market.secret("other")).unwrap(), followers).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || serve_prices(&listener, door));
    // One that hears a first price.
    let follow = |key: &Caller| {
        let mut follower = Follower::new(key.call(&address, &server).unwrap()).unwrap();
        follower.next_message().map(|_| follower)
    };

    let mut calls: Vec<Follower> = (0..MOST_CALLS_EACH).map(|_| follow(&ana).unwrap()).collect();
    let one_too_many = "the other end says no: this key has 4 calls already: end one first";
    for _ in 0..3 {
        assert_eq!(refusal(follow(&ana)), one_too_many);
    }
    follow(&ben).unwrap();
    assert!(calls.iter_mut().all(|call| call.next_message().unwrap().is_some()));

    // The server sees it when it says the next price.
    calls.pop();
    let start = Instant::now();
    while let Err(error) = follow(&ana) {
        assert_eq!(error.to_string(), one_too_many);
        assert!(start.elapsed() < Duration::from_secs(20), "the place never came back");
    }
}

/// A server that is not ours, or one that was changed: 5 MB in one line.
#[test]
fn neutral_a_message_without_end_is_stopped_at_its_limit() {
    let (mut server, follower) = both_ends();
    let mut follower = Follower::new(follower).unwrap();
    let endless = "x".repeat(5_000_000);
    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    parameters.set(CompressionParameter::WindowLog(Some(18))).unwrap();
    let mut encoder = Encoder::with_parameters(Vec::new(), &parameters);
    encoder.write_all(endless.as_bytes()).unwrap();
    server.say("prices", &encoder.finish().unwrap()).unwrap();
    let error = follower.next_message().unwrap_err();
    assert_eq!(error.to_string(), "a message is too long, or cut");
}

/// It would make the call fall at the other end, and the server would not know why.
#[test]
fn breaking_a_message_that_no_follower_accepts_is_refused_before_it_leaves() {
    let (mut sender, mut follower) = followed();
    let longest = "x".repeat(4_096);
    sender.send(std::slice::from_ref(&longest)).unwrap();
    for refused in [format!("{longest}x"), "two\nlines".to_owned()] {
        let error = sender.send(&["before".to_owned(), refused.clone()]).unwrap_err().to_string();
        let expected = format!("a message of {} bytes, ", refused.len());
        assert!(error.starts_with(&expected), "{error}");
        assert!(error.ends_with(": 4096 bytes at most, on one line"), "{error}");
    }
    sender.send(&["after".to_owned()]).unwrap();
    assert_eq!(follower.next_message().unwrap().unwrap(), longest);
    assert_eq!(follower.next_message().unwrap().unwrap(), "after");
}

/// Each `send` costs 56 bytes on the line, for every follower: one without news costs none.
#[test]
fn derived_nothing_leaves_when_there_is_nothing_to_say() {
    let (server, mut follower) = both_ends();
    let mut sender = PriceSender::new(server).unwrap();
    sender.send(&[]).unwrap();
    assert_eq!(follower.hear_within(Duration::from_millis(300)).unwrap(), None);
    sender.send(&["news".to_owned()]).unwrap();
    assert!(follower.hear_within(Duration::from_secs(20)).unwrap().is_some());
}

/// A server that wakes up ten times a second, and has nothing to say most of the time: no byte was taken for the end.
#[test]
fn neutral_a_moment_without_news_does_not_end_the_call() {
    let (mut server, follower) = both_ends();
    // Another version of the server may still say nothing in so many words.
    server.say("prices", b"").unwrap();
    let (mut sender, mut follower) =
        (PriceSender::new(server).unwrap(), Follower::new(follower).unwrap());
    for round in 0..3 {
        sender.send(&[]).unwrap();
        sender.send(&[format!("price {round}")]).unwrap();
        sender.send(&[]).unwrap();
        assert_eq!(follower.next_message().unwrap().unwrap(), format!("price {round}"));
    }
}

#[test]
fn inverse_messages_of_every_length_come_back() {
    let messages: Vec<String> = (0..2_000).map(|length| "ab".repeat(length)).collect();
    let (mut sender, mut follower) = followed();
    thread::scope(|scope| {
        scope.spawn(|| messages.chunks(100).for_each(|ready| sender.send(ready).unwrap()));
        for message in &messages {
            assert!(follower.next_message().unwrap().unwrap() == *message);
        }
    });
}

#[test]
fn derived_the_demonstration_shows_what_each_attack_gives() {
    let start = Instant::now();
    let lines = demonstration::run().unwrap();
    assert_eq!(lines[1], "encrypted, on the line: more than 4× less");
    let outcomes: Vec<&str> = lines[2..].iter().map(|line| line[28..].trim()).collect();
    let in_the_middle = CallError::SomebodyElse.to_string();
    let refused = CallError::Refused.to_string();
    let expected = [
        "10000 trades came",
        "they read nothing",
        "the call ends, without a price",
        "let in 0 times",
        &in_the_middle,
        &refused,
        "10000 trades came",
    ];
    assert_eq!(outcomes, expected);
    assert!(start.elapsed() < Duration::from_secs(60));
}

/// Compressed is not encrypted: anybody opens it.
#[test]
fn derived_what_is_only_compressed_is_read_by_who_listens() {
    let trades = trades_of(0).join("\n");
    let packed = encode_all(trades.as_bytes(), CompressionLevel::DEFAULT).unwrap();
    assert!(can_be_opened(&[b"a heading".as_slice(), &packed].concat()));
    assert!(!can_be_opened(&packed[1..]));
}

/// `println!` would stop the program there, and a cut line would pass for a reader who has enough.
#[test]
fn derived_a_cut_line_is_a_failure_and_a_reader_who_leaves_is_not() {
    let (sender, follower) = followed();
    drop(sender);
    let error = print_prices(follower).unwrap_err();
    assert_ne!(error.downcast_ref::<io::Error>().unwrap().kind(), io::ErrorKind::BrokenPipe);
}
