use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::*;
use crate::attacker::{attack, next_call_within};
use crate::on_the_way::Loot;
use next_call::next_call;

#[path = "../../p2p/shared/next_call.rs"]
mod next_call;

/// Somebody on the way takes two words for two when they have the first one before the second one comes, and when that one comes within two seconds.
/// Right between the two: a busy computer may wake them late.
const TIME_BETWEEN_TWO_WORDS: Duration = Duration::from_secs(1);

/// A program with no protection at all: it answers `kept` to whatever it hears, and tells the test what that was.
struct NaiveProgram {
    address: SocketAddr,
    /// Somebody has called, and may not have said anything yet.
    is_called: Receiver<()>,
    heard: Receiver<String>,
}

impl NaiveProgram {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let ((says_called, is_called), (sender, heard)) = (channel(), channel());
        thread::spawn(move || {
            for caller in listener.incoming() {
                let (mut caller, mut order) = (caller.unwrap(), String::new());
                says_called.send(()).ok(); // the test may have ended
                caller.read_to_string(&mut order).unwrap();
                caller.write_all(b"kept").unwrap();
                if sender.send(order).is_err() {
                    return;
                }
            }
        });
        Self { address, is_called, heard }
    }

    /// Calls `address`, that leads here, and gives the answer. Two writes, as a call has.
    fn order_at(&self, address: SocketAddr) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.set_nodelay(true).unwrap();
        // Whoever is on the way has our call, and has made theirs.
        self.is_called.recv_timeout(Duration::from_secs(20)).unwrap();
        stream.write_all(b"pay ").unwrap();
        thread::sleep(TIME_BETWEEN_TWO_WORDS);
        stream.write_all(b"5 to ana").unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }
}

/// Puts the attacker in front of `target`.
fn on_the_way(target: SocketAddr, kind: Attack) -> (SocketAddr, JoinHandle<Loot>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (says, is_there) = channel();
    let attacker = thread::spawn(move || {
        says.send(()).unwrap();
        attack(&listener, target, kind).unwrap()
    });
    is_there.recv().unwrap();
    (address, attacker)
}

#[test]
fn passing_an_order_in_clear_is_read_by_somebody_who_listens() {
    let target = NaiveProgram::new();
    let (address, attacker) = on_the_way(target.address, Attack::Listen);
    assert_eq!(target.order_at(address), "kept");
    assert_eq!(target.heard.recv().unwrap(), "pay 5 to ana");
    let loot = attacker.join().unwrap();
    assert_eq!(loot.bytes, b"pay 5 to anakept");
    assert_eq!(loot.lines[1..], ["pay 5 to anakept"]);
}

#[test]
fn breaking_an_order_in_clear_is_changed_without_a_word() {
    let target = NaiveProgram::new();
    let (address, attacker) = on_the_way(target.address, Attack::Change);
    assert_eq!(target.order_at(address), "kept");
    assert_eq!(target.heard.recv().unwrap(), "pay 5 to!ana");
    attacker.join().unwrap();
}

#[test]
fn inverse_an_order_in_clear_that_is_said_again_is_obeyed_again() {
    let target = NaiveProgram::new();
    let (address, attacker) = on_the_way(target.address, Attack::Replay);
    assert_eq!(target.order_at(address), "kept");
    let loot = attacker.join().unwrap();
    let again =
        "the same bytes again, in a new call: 4 bytes came back, then the other end hung up";
    assert_eq!(loot.lines[2], again);
    assert_eq!(
        [target.heard.recv().unwrap(), target.heard.recv().unwrap()],
        ["pay 5 to ana", "pay 5 to ana"]
    );
}

/// In the middle of two calls, the attacker reads what both encrypt: that is why each end must know who the other is.
#[test]
fn derived_encryption_alone_does_not_keep_the_middle_out() {
    use bitcoin2050_p2p::command::CommandName;
    use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
    use bitcoin2050_p2p::message::{MessageFrame, NetworkMessage};
    use bitcoin2050_p2p::network::Network;
    use bitcoin2050_p2p::transport::TransportKind;

    let settings = ConnectionSettings::new(Network::Mainnet, Duration::from_secs(20));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (address, attacker) = on_the_way(listener.local_addr().unwrap(), Attack::Between);
    let command = CommandName::from_text("order").unwrap();
    let order = NetworkMessage::Unknown(MessageFrame { command, payload: b"pay 5".to_vec() });
    let sent = order.clone();
    let caller = thread::spawn(move || {
        let mut caller =
            PeerConnection::connect(address, &settings, TransportKind::V2Encrypted).unwrap();
        caller.send(&sent).unwrap();
        caller.shutdown().unwrap();
    });
    let mut target = next_call(listener, settings);
    assert_eq!(target.receive().unwrap(), order);
    target.shutdown().unwrap();
    caller.join().unwrap();
    let loot = attacker.join().unwrap();
    assert_eq!(loot.bytes, b"pay 5");
    assert_eq!(loot.lines[0], "-> order: 5 bytes");
}

#[test]
fn neutral_only_this_computer_may_call_unless_more_is_asked() {
    assert!(listen("127.0.0.1:0", None).is_ok());
    assert!(listen("localhost:0", None).is_ok());
    let without_a_port = listen("127.0.0.1", None).unwrap_err();
    assert_eq!(without_a_port, "127.0.0.1: give an address and a port, as in 127.0.0.1:7100");
    let refused = listen("0.0.0.0:0", None).unwrap_err();
    let advice = "other computers could call here: listen on 127.0.0.1, or add --from-anywhere";
    assert_eq!(refused, format!("0.0.0.0:0: {advice}"));
    assert!(listen("0.0.0.0:0", Some("--from-anywhere")).is_ok());
    let unknown = listen("127.0.0.1:0", Some("--all")).unwrap_err();
    assert_eq!(unknown, "--all: the only option is --from-anywhere");
}

#[test]
fn breaking_an_attack_or_an_address_that_does_not_exist_is_refused() {
    let refusal = |kind, target| run(kind, "127.0.0.1:0", target, None).unwrap_err();
    let kinds = "steal: an attack is listen, change, replay or between";
    assert_eq!(refusal("steal", "127.0.0.1:1"), kinds);
    assert!(refusal("listen", "127.0.0.1").starts_with("127.0.0.1: "));
}

/// Whoever was to call has found no port left, or no file. The attacker waited for them for ever, and so did a demonstration that waited for
/// the attacker.
#[test]
fn breaking_a_call_that_never_comes_is_not_waited_for_without_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    for kind in [Attack::Listen, Attack::Between] {
        let error = next_call_within(Duration::from_millis(50), &listener, kind).err().unwrap();
        assert_eq!(error.to_string(), "nobody has called");
    }
}

/// The password of a web page goes by in a line of its own; a call that is encrypted shows nothing.
#[test]
fn derived_a_password_in_clear_is_shown_and_noise_is_not() {
    let target = NaiveProgram::new();
    let (address, attacker) = on_the_way(target.address, Attack::Listen);
    let mut browser = TcpStream::connect(address).unwrap();
    browser.write_all(b"GET / HTTP/1.1\r\nAuthorization: Bearer hush\r\n\r\n").unwrap();
    browser.shutdown(Shutdown::Write).unwrap();
    assert_eq!(attacker.join().unwrap().lines[1..], ["Authorization: Bearer hush"]);

    let target = NaiveProgram::new();
    let (address, attacker) = on_the_way(target.address, Attack::Listen);
    let mut noise = TcpStream::connect(address).unwrap();
    noise.write_all(&(0..=255).collect::<Vec<u8>>()[128..]).unwrap();
    noise.shutdown(Shutdown::Write).unwrap();
    assert_eq!(attacker.join().unwrap().lines[1..], ["no text to read in them"]);
}

/// A program with no protection that does not wait for its caller to hang up: it hears one piece, tells it to the test, and answers `ok`.
fn program_of_one_piece() -> (SocketAddr, Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, heard) = channel();
    thread::spawn(move || {
        for caller in listener.incoming() {
            let (mut caller, mut piece) = (caller.unwrap(), [0; 8192]);
            let count = caller.read(&mut piece).unwrap();
            caller.write_all(b"ok").unwrap();
            if sender.send(piece[..count].to_vec()).is_err() {
                return;
            }
        }
    });
    (address, heard)
}

/// Says one thing, waits for the answer as a browser does, and gives what the attacker shows.
fn shown_after(said: &[u8], target: SocketAddr, kind: Attack) -> Vec<String> {
    let (address, attacker) = on_the_way(target, kind);
    let mut stream = TcpStream::connect(address).unwrap();
    stream.write_all(said).unwrap();
    stream.read_to_end(&mut Vec::new()).unwrap();
    drop(stream);
    attacker.join().unwrap().shown().cloned().collect()
}

/// Bytes that no person can read, the same at each run.
fn noise(count: usize) -> Vec<u8> {
    let mut state = 1_u64;
    let next = |_| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        state.to_be_bytes()[0]
    };
    (0..count).map(next).collect()
}

#[test]
fn breaking_a_password_of_a_few_letters_is_shown_and_nobody_is_told_that_there_is_no_text() {
    let (target, _heard) = program_of_one_piece();
    for (said, shown) in [
        ("open 1234\n", r#"the caller said "open 1234\n""#),
        ("0007", r#"the caller said "0007""#),
        ("clé dorée\n", r#"the caller said "clé dorée\n""#),
    ] {
        let lines = shown_after(said.as_bytes(), target, Attack::Listen);
        assert_eq!(lines[1..], [shown, r#"and heard "ok""#]);
    }
}

#[test]
fn breaking_an_order_said_in_one_piece_is_changed_too() {
    let (target, heard) = program_of_one_piece();
    let lines = shown_after(b"open 1234\n", target, Attack::Change);
    assert_eq!(heard.recv().unwrap(), b"open!1234\n");
    assert_eq!(lines[1], r#"one bit was changed: byte 5 of the caller, " " became "!""#);
    // Of a request, the first line says what is wanted.
    shown_after(b"GET /a HTTP/1.1\r\nHost: shop\r\n\r\n", target, Attack::Change);
    assert_eq!(heard.recv().unwrap(), b"GET /a ITTP/1.1\r\nHost: shop\r\n\r\n");
}

/// The first bytes of an encrypted call are a key, and nobody else knows it: they go by as they are. When nothing else is said, the change is
/// made in a call of its own.
#[test]
fn inverse_what_may_be_a_key_goes_by_as_it_is_and_is_changed_in_a_new_call() {
    let (target, heard) = program_of_one_piece();
    let lines = shown_after(&[0, 0xff, 7], target, Attack::Change);
    let next = || heard.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!([next(), next()], [[0, 0xff, 7], [0, 0xfe, 7]]);
    let change = r#"one bit was changed: byte 2 of the caller, "\xff" became "\xfe""#;
    let outcome = "2 bytes came back, then the other end hung up";
    assert_eq!(lines[1], format!("said again in a new call, {change}: {outcome}"));
}

#[test]
fn breaking_an_attack_that_could_change_nothing_does_not_reassure() {
    let target = NaiveProgram::new();
    let (address, attacker) = on_the_way(target.address, Attack::Change);
    TcpStream::connect(address).unwrap().shutdown(Shutdown::Write).unwrap();
    let lines: Vec<String> = attacker.join().unwrap().shown().cloned().collect();
    assert_eq!(lines[1], "nothing was changed, this says nothing of your program");
}

/// An encrypted call has short words too, by chance. In a call that has more of them, or few, they are shown.
#[test]
fn derived_the_words_of_a_long_call_are_shown_unless_chance_writes_as_many() {
    let listen = |said: &[u8]| {
        let (target, _heard) = program_of_one_piece();
        shown_after(said, target, Attack::Listen)
    };
    let encrypted = listen(&noise(4_000))[1..].to_vec();
    assert_eq!(encrypted[0], "no text to read in them");
    let by_chance = " words of 4 to 15 signs, where chance alone writes about 50: a short secret would not stand out";
    let count = encrypted[1].strip_suffix(by_chance).unwrap().parse::<usize>().unwrap();
    assert!((21..=78).contains(&count), "{count}");

    let silence = "\n".repeat(1_500);
    let few = listen(format!("pin 0007{silence}").as_bytes());
    assert_eq!(few[2], r#"words of 4 to 15 signs, by chance or not: "pin 0007""#);
    let many = listen(["pin 0007", &silence, &"a word\n".repeat(49)].concat().as_bytes());
    assert!(
        many[2].starts_with(r#"words of 4 to 15 signs, by chance or not: "pin 0007" "a word" "#)
    );
    assert_eq!(many[2].matches(r#" "a word""#).count(), 49);
}

#[test]
fn neutral_every_text_of_the_caller_is_there_and_the_others_are_counted() {
    let header = "Accept-Language: en\r\n";
    let texts = [header.repeat(25), header.repeat(30)].map(String::into_bytes);
    let bytes = texts.concat();
    let shown = crate::on_the_way::texts_in(&bytes, 25);
    assert_eq!(shown.len(), 26);
    assert_eq!(shown[25], "and 30 more texts in what came back");
}
