//! Who comes in, and everybody who does not.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bitcoin2050_p2p::command::CommandName;
use bitcoin2050_p2p::connection::{
    ConnectionError, ConnectionSettings, PeerConnection, SocketOperation,
};
use bitcoin2050_p2p::message::{MessageFrame, NetworkMessage, UserAgent};
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::LocalNode;
use bitcoin2050_p2p::transport::TransportKind;
use bitcoin2050_p521_schnorr::SecretKey;

use crate::known_peer::*;

const PURPOSE: &str = "tests v1";
const LONG_ENOUGH: Duration = Duration::from_secs(20);

/// A server, those that it knows, `ana` and `ben`, and the keys of a stranger. The folder goes away at the end.
struct House {
    folder: PathBuf,
    door: Arc<Door>,
    server: Person,
}

type Caller = Result<KnownPeer, CallError>;

impl House {
    fn new(test: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("known-peer-{}-{test}", std::process::id()));
        fs::create_dir_all(folder.join("people")).unwrap();
        let named = |name: &str| folder.join(name).to_string_lossy().into_owned();
        let server = Person { name: "server".to_owned(), ..new_keys(&named("server")).unwrap() };
        for name in ["ana", "ben", "stranger"] {
            new_keys(&named(name)).unwrap();
        }
        for name in ["ana.public", "ben.public"] {
            fs::copy(folder.join(name), folder.join("people").join(name)).unwrap();
        }
        let people = People::in_folder(&folder.join("people")).unwrap();
        let own_key = read_secret_key(&folder.join("server.secret")).unwrap();
        let door = Arc::new(Door::new(PURPOSE, own_key, people));
        Self { folder, door, server }
    }

    fn key_of(&self, name: &str) -> SecretKey {
        read_secret_key(&self.folder.join(format!("{name}.secret"))).unwrap()
    }

    /// Answers one call, and gives who came in.
    fn answers_one(&self) -> (SocketAddr, JoinHandle<Caller>) {
        let (listener, address) = open_port();
        let door = Arc::clone(&self.door);
        let caller = thread::spawn(move || {
            door.let_in(PeerConnection::accept(&listener, &settings()).unwrap())
        });
        (address, caller)
    }

    /// Answers every call: it says back what it hears.
    fn echoes(&self) -> SocketAddr {
        let (listener, address) = open_port();
        let door = Arc::clone(&self.door);
        thread::spawn(move || {
            serve(&listener, &door, |_, caller| {
                let Ok(mut peer) = caller else { return };
                while let Ok(heard) = peer.hear("say") {
                    peer.say("said", &heard).unwrap();
                }
            })
        });
        address
    }

    fn call(&self, address: SocketAddr, name: &str) -> Caller {
        call(&address.to_string(), PURPOSE, &self.key_of(name), &self.server)
    }
}

impl Drop for House {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok();
    }
}

fn open_port() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    (listener, address)
}

fn settings() -> ConnectionSettings {
    ConnectionSettings::new(Network::Mainnet, LONG_ENOUGH)
}

/// The reason of a refusal.
fn refusal(caller: Caller) -> CallError {
    caller.err().unwrap()
}

/// Somebody who wrote their own program, and says what they like.
struct Forger(PeerConnection);

impl Forger {
    fn call(address: SocketAddr) -> Self {
        let connection = PeerConnection::connect(address, &settings(), TransportKind::V2Encrypted);
        Self(connection.unwrap()).greeted()
    }

    fn answer(listener: &TcpListener) -> Self {
        Self(PeerConnection::accept(listener, &settings()).unwrap()).greeted()
    }

    fn greeted(mut self) -> Self {
        self.say("x-hello", b"");
        self.0.flush().unwrap();
        self.hear("x-hello");
        self
    }

    fn say(&mut self, word: &str, payload: &[u8]) {
        let command = CommandName::from_text(word).unwrap();
        self.0.send_frame(&MessageFrame { command, payload: payload.to_vec() }).unwrap();
    }

    fn hear(&mut self, expected: &str) -> Vec<u8> {
        let NetworkMessage::Unknown(frame) = self.0.receive().unwrap() else { panic!() };
        assert_eq!(frame.command.as_text(), expected);
        frame.payload
    }
}

#[test]
fn passing_two_who_know_each_other_talk_both_ways() {
    let house = House::new("passing");
    let (address, caller) = house.answers_one();
    let mut server = house.call(address, "ana").unwrap();
    let mut ana = caller.join().unwrap().unwrap();
    assert_eq!((ana.person.name.as_str(), server.person.name.as_str()), ("ana", "server"));
    for size in [0, 1, 70_000, MOST_BYTES] {
        let bytes: Vec<u8> = (0..=250).cycle().take(size).collect();
        let speaking = bytes.clone();
        let said = thread::spawn(move || {
            server.say("question", &speaking).unwrap();
            assert!(server.hear("answer").unwrap() == speaking);
            server
        });
        assert!(ana.hear("question").unwrap() == bytes);
        ana.say("answer", &bytes).unwrap();
        server = said.join().unwrap();
    }
}

#[test]
fn breaking_a_stranger_is_refused_and_does_not_learn_why() {
    let house = House::new("stranger");
    let (address, caller) = house.answers_one();
    assert_eq!(refusal(house.call(address, "stranger")), CallError::Refused);
    assert_eq!(refusal(caller.join().unwrap()), CallError::NotInTheList);
}

/// Their public keys are public: anybody can show one, and nobody else can sign with it. The server is in no list of its own, and its
/// signature, sent back to it, is worth nothing either.
#[test]
fn breaking_somebody_who_shows_the_key_of_another_is_refused() {
    let house = House::new("forged");
    fs::copy(house.folder.join("server.public"), house.folder.join("people/server.public"))
        .unwrap();
    for (shown, signature_of_the_server) in [("ana", false), ("server", true)] {
        let (address, caller) = house.answers_one();
        let mut forger = Forger::call(address);
        let proof = forger.hear("x-proof");
        let key = house.key_of(shown).public_key().to_bytes();
        let signature = if signature_of_the_server { proof } else { vec![1; proof.len()] };
        forger.say("x-caller", &[&key[..], &signature].concat());
        assert_eq!(forger.hear("x-refused"), b"");
        assert_eq!(refusal(caller.join().unwrap()), CallError::NotSignedBy(shown.to_owned()));
    }
}

/// Ana calls somebody who has a call of their own to the server, and who passes her signature on. It is for another call.
#[test]
fn breaking_the_signature_of_one_call_is_worth_nothing_in_another() {
    let house = House::new("session");
    let other_server = House::new("session-2");
    let (address, caller) = house.answers_one();
    let (listener, forger_address) = open_port();
    let own_key = other_server.key_of("server");
    let forger = thread::spawn(move || {
        // They answer as themselves: Ana knows them, and signs.
        let mut ana = Forger::answer(&listener);
        let session = *ana.0.session_id().unwrap().as_bytes();
        let text = [&b"known-peer v1, the one who answers: "[..], &session, PURPOSE.as_bytes()];
        ana.say("x-proof", &own_key.sign(&text.concat(), &[7; 32]).unwrap());
        let signed_by_ana = ana.hear("x-caller");
        let mut server = Forger::call(address);
        server.hear("x-proof");
        server.say("x-caller", &signed_by_ana);
        server.hear("x-refused");
        ana.say("x-refused", b"");
    });
    let ana = house.key_of("ana");
    let outcome = call(&forger_address.to_string(), PURPOSE, &ana, &other_server.server);
    assert_eq!(refusal(outcome), CallError::Refused);
    assert_eq!(refusal(caller.join().unwrap()), CallError::NotSignedBy("ana".to_owned()));
    forger.join().unwrap();
}

/// She hangs up before she says who she is.
#[test]
fn breaking_the_caller_tells_nothing_to_a_server_that_is_not_the_one() {
    let house = House::new("middle");
    let (listener, address) = open_port();
    let forger = thread::spawn(move || {
        let mut ana = Forger::answer(&listener);
        ana.say("x-proof", &[1; 131]);
        ana.0.receive().unwrap_err()
    });
    let refused = refusal(house.call(address, "ana"));
    assert_eq!(refused, CallError::SomebodyElse("server".to_owned()));
    assert!(refused.to_string().starts_with("this is not server: "), "{refused}");
    assert_eq!(forger.join().unwrap(), ConnectionError::PeerClosed);
}

#[test]
fn breaking_a_call_made_for_another_program_is_refused() {
    let house = House::new("purpose");
    let (address, _caller) = house.answers_one();
    let ana = house.key_of("ana");
    let refused = refusal(call(&address.to_string(), "another program", &ana, &house.server));
    assert_eq!(refused, CallError::SomebodyElse("server".to_owned()));
}

#[test]
fn breaking_a_call_that_anybody_could_read_is_refused() {
    let house = House::new("plain");
    let (address, caller) = house.answers_one();
    let mut node =
        PeerConnection::connect(address, &settings(), TransportKind::V1Plaintext).unwrap();
    let software = UserAgent::new(b"/node:1/".to_vec()).unwrap();
    let hello = LocalNode::client(software).version_message(address).unwrap();
    node.send(&NetworkMessage::Version(hello)).unwrap();
    assert_eq!(refusal(caller.join().unwrap()), CallError::NotEncrypted);
}

#[test]
fn breaking_a_node_is_not_one_of_ours() {
    let house = House::new("node");
    let (address, caller) = house.answers_one();
    let connection = PeerConnection::connect(address, &settings(), TransportKind::V2Encrypted);
    let mut node = connection.unwrap();
    node.send(&NetworkMessage::Verack).unwrap();
    node.flush().unwrap();
    assert_eq!(refusal(caller.join().unwrap()), CallError::NotOurs);
}

#[test]
fn breaking_a_message_that_is_too_long_is_refused_at_both_ends() {
    let house = House::new("long");
    let (address, caller) = house.answers_one();
    let mut server = house.call(address, "ana").unwrap();
    let mut ana = caller.join().unwrap().unwrap();
    let too_long = vec![0; MOST_BYTES + 1];
    assert_eq!(server.say("much", &too_long), Err(CallError::TooLong(MOST_BYTES + 1)));
    // Nothing of it has left: the call goes on.
    server.say("little", b"!").unwrap();
    assert_eq!(ana.hear("little").unwrap(), b"!");
}

/// What a person of the list says no to is for the other to read, but it does not move their cursor.
#[test]
fn breaking_a_request_that_is_declined_ends_with_the_reason() {
    let house = House::new("declined");
    let (address, caller) = house.answers_one();
    let mut server = house.call(address, "ana").unwrap();
    let mut ana = caller.join().unwrap().unwrap();
    ana.decline("closed\u{1b}[2J on Sunday").unwrap();
    let declined = server.hear("answer").unwrap_err();
    assert_eq!(declined, CallError::Declined("closed [2J on Sunday".to_owned()));
    ana.say("other", b"").unwrap();
    let unexpected = CallError::AnotherWord { heard: "other".into(), expected: "answer".into() };
    assert_eq!(server.hear("answer").unwrap_err(), unexpected);
}

/// What the other end says goes on our screen, and never as something else.
#[test]
fn derived_what_the_other_end_says_is_shown_as_it_is() {
    let said = "no\u{1b}[2J, 5 \u{20ac}\u{202e}001\u{2028}yes \u{200b}".as_bytes();
    assert_eq!(readable(said), "no [2J, 5 \u{20ac}<U+202E>001 yes <U+200B>");
}

#[test]
fn neutral_the_words_of_nodes_are_words_like_others_here() {
    let house = House::new("words");
    let (address, caller) = house.answers_one();
    let mut server = house.call(address, "ana").unwrap();
    let mut ana = caller.join().unwrap().unwrap();
    for word in ["version", "verack", "block", "ping", "headers", "inv"] {
        server.say(word, b"mine").unwrap();
        assert_eq!(ana.hear(word).unwrap(), b"mine", "{word}");
    }
}

#[test]
fn neutral_silence_is_no_error_and_loses_nothing() {
    let house = House::new("silence");
    let (address, caller) = house.answers_one();
    let mut server = house.call(address, "ana").unwrap();
    let mut ana = caller.join().unwrap().unwrap();
    let turn = Duration::from_millis(20);
    assert_eq!(ana.hear_within(turn).unwrap(), None);
    server.say("late", b"1").unwrap();
    let heard = std::iter::repeat_with(|| ana.hear_within(turn).unwrap()).find_map(|heard| heard);
    assert_eq!(heard.unwrap(), ("late".to_owned(), b"1".to_vec()));
    ana.set_patience(turn);
    assert_eq!(ana.hear("late").unwrap_err(), CallError::Silence);
}

#[test]
fn inverse_somebody_whose_key_is_taken_away_no_longer_comes_in() {
    let house = House::new("inverse");
    let address = house.echoes();
    let ben = house.call(address, "ben").unwrap();
    let as_ben = Person { name: "ben".to_owned(), key: *house.key_of("ben").public_key() };
    assert_eq!(house.door.still_lets_in(&as_ben), Ok(true));
    fs::remove_file(house.folder.join("people/ben.public")).unwrap();
    assert_eq!(house.door.still_lets_in(&as_ben), Ok(false));
    assert_eq!(refusal(house.call(address, "ben")), CallError::Refused);
    assert!(house.call(address, "ana").is_ok());
    ben.hang_up().unwrap();
}

#[test]
fn inverse_keys_are_read_back_and_never_written_over() {
    let house = House::new("keys");
    let named = |file: &str| house.folder.join(file);
    let ana = read_person(&named("ana.public")).unwrap();
    assert_eq!((ana.name.as_str(), &ana.key), ("ana", house.key_of("ana").public_key()));
    let public = fs::read_to_string(named("ana.public")).unwrap();
    assert!(public.trim().ends_with(&digits_of(&ana.key).replace(' ', "")), "{public}");

    let before = fs::read(named("ana.secret")).unwrap();
    let error = new_keys(&named("ana").to_string_lossy()).err().unwrap().to_string();
    let taken = "ana.secret: there is a file of this name already: take another name";
    assert!(error.ends_with(taken), "{error}");
    fs::remove_file(named("ana.secret")).unwrap();
    // With the public key alone still there, no secret one is left behind either.
    assert!(new_keys(&named("ana").to_string_lossy()).is_err());
    assert!(!named("ana.secret").exists());

    // The power went off between the two: the next try finishes the same key.
    let ben = named("ben").to_string_lossy().into_owned();
    fs::remove_file(named("ben.public")).unwrap();
    assert_eq!(new_keys(&ben).unwrap().key, *house.key_of("ben").public_key());
    fs::remove_file(named("ben.public")).unwrap();
    fs::write(named("ben.secret"), &before[..100]).unwrap();
    let error = new_keys(&ben).err().unwrap().to_string();
    assert!(error.ends_with("or delete this file if it never signed anything"), "{error}");
}

#[cfg(unix)]
#[test]
fn breaking_a_secret_key_that_others_can_read_is_not_used() {
    use std::os::unix::fs::PermissionsExt;
    let house = House::new("mode");
    let path = house.folder.join("ana.secret");
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let error = read_secret_key(&path).err().unwrap().to_string();
    assert!(error.ends_with(&format!("others can read this key: chmod 600 {}", path.display())));
}

#[test]
fn breaking_a_file_that_is_no_key_is_seen_at_the_start() {
    let house = House::new("no-key");
    let people = house.folder.join("people");
    fs::write(people.join("notes.txt"), "not a key, and not looked at").unwrap();
    assert!(People::in_folder(&people).is_ok());
    fs::write(people.join("a-friend.public"), "0300").unwrap();
    let error = People::in_folder(&people).err().unwrap().to_string();
    assert!(error.contains("a-friend.public: "), "{error}");
    fs::write(people.join("a-friend.public"), "0".repeat(132)).unwrap();
    let error = People::in_folder(&people).err().unwrap().to_string();
    assert!(error.ends_with("these are zeros: this key was never written"), "{error}");
    // Added while the server runs, and read before the key of Ana, it does not keep her out.
    let address = house.echoes();
    assert!(house.call(address, "ana").is_ok());
}

/// Passes a call of Ana on to the server, and gives a copy of what she said. `change` has every piece of it but the first, her key. The
/// line is cut once she has said nothing for `silence`.
fn on_the_way(
    server: SocketAddr,
    change: fn(&mut [u8]),
    silence: Option<Duration>,
) -> (SocketAddr, JoinHandle<Vec<u8>>) {
    let (listener, address) = open_port();
    let recorder = thread::spawn(move || {
        let (mut ana, _) = listener.accept().unwrap();
        ana.set_read_timeout(silence).unwrap();
        let mut server = TcpStream::connect(server).unwrap();
        let (mut to_ana, mut from_server) = (ana.try_clone().unwrap(), server.try_clone().unwrap());
        thread::spawn(move || std::io::copy(&mut from_server, &mut to_ana));
        let (mut said, mut piece) = (Vec::new(), [0; 4096]);
        while let Ok(count @ 1..) = ana.read(&mut piece) {
            if said.len() > 64 {
                change(&mut piece[..count]);
            }
            said.extend_from_slice(&piece[..count]);
            if server.write_all(&piece[..count]).is_err() {
                break;
            }
        }
        server.shutdown(Shutdown::Write).ok();
        said
    });
    (address, recorder)
}

/// Where a change falls, and so what the server sees of it, depends on how the network cuts the call. Nobody comes in for all that.
#[test]
fn breaking_a_call_that_was_changed_on_the_way_lets_nobody_in() {
    let house = House::new("changed");
    let last_byte: fn(&mut [u8]) = |piece| *piece.last_mut().unwrap() ^= 1;
    let first_byte: fn(&mut [u8]) = |piece| piece[0] ^= 1;
    for change in [last_byte, first_byte] {
        let (address, caller) = house.answers_one();
        let (forged, _recorder) = on_the_way(address, change, Some(Duration::from_secs(1)));
        let of_the_caller = house.call(forged, "ana").err();
        let is_cut = matches!(&of_the_caller, Some(error) if error.is_a_cut() || *error == CallError::Silence);
        assert!(is_cut, "{of_the_caller:?}");
        let refusal = refusal(caller.join().unwrap());
        // When the change is in the mark that the server waits for before the first message, both ends wait, until the line is cut.
        let is_refused = matches!(refusal, CallError::Silence | CallError::Connection(_));
        assert!(is_refused, "{refusal}");
    }
}

#[test]
fn breaking_bytes_that_mean_nothing_are_refused_in_words() {
    let house = House::new("noise");
    let (address, caller) = house.answers_one();
    TcpStream::connect(address).unwrap().write_all(&[7; 6_000]).unwrap();
    let refusal = refusal(caller.join().unwrap()).to_string();
    let reason = "refused: this was changed on the way, or was not made for this call (";
    assert!(refusal.starts_with(reason), "{refusal}");
}

/// She comes in, and somebody has a copy of every byte. The next day, they say it all again.
#[test]
fn breaking_a_call_that_was_recorded_lets_nobody_in_the_second_time() {
    let house = House::new("recorded");
    let (address, caller) = house.answers_one();
    let (recorded, recorder) = on_the_way(address, |_| {}, None);
    let server = house.call(recorded, "ana").unwrap();
    let ana = caller.join().unwrap().unwrap();
    assert_eq!(ana.person.name, "ana");
    let ana = thread::spawn(|| ana.hang_up());
    assert_eq!((server.hang_up(), ana.join().unwrap()), (Ok(()), Ok(())));
    let said = recorder.join().unwrap();

    let (address, caller) = house.answers_one();
    let mut again = TcpStream::connect(address).unwrap();
    again.write_all(&said).unwrap();
    again.shutdown(Shutdown::Write).unwrap();
    let refusal = refusal(caller.join().unwrap());
    assert!(matches!(refusal, CallError::Connection(_)), "{refusal}");
}

/// One letter now and then, for ever: the time is for the whole of what they must say.
#[test]
fn derived_a_stranger_who_goes_slowly_is_let_go_and_holds_nobody() {
    let house = House::new("slow");
    let address = house.echoes();
    let mut slow = TcpStream::connect(address).unwrap();
    let started = Instant::now();
    let slow_one = thread::spawn(move || {
        while started.elapsed() < LONG_ENOUGH && slow.write_all(b"?").is_ok() {
            thread::sleep(Duration::from_millis(500));
        }
        started.elapsed()
    });
    for _ in 0..3 {
        let asked = Instant::now();
        let mut server = house.call(address, "ana").unwrap();
        server.say("say", b"hello").unwrap();
        assert_eq!(server.hear("said").unwrap(), b"hello");
        assert!(asked.elapsed() < Duration::from_secs(5));
    }
    assert!(slow_one.join().unwrap() < LONG_ENOUGH);
}

/// Twenty-four tills behind one box, at the same second: those above sixteen threw the first ones out, who were saying who they are.
#[test]
fn passing_a_whole_shop_comes_in_at_the_same_second() {
    let house = House::new("shop");
    let address = house.echoes();
    let ready = std::sync::Barrier::new(24);
    for _ in 0..5 {
        thread::scope(|scope| {
            for _ in 0..24 {
                scope.spawn(|| {
                    ready.wait();
                    let mut server = house.call(address, "ana").unwrap();
                    server.say("say", b"hello").unwrap();
                    assert_eq!(server.hear("said").unwrap(), b"hello");
                });
            }
        });
    }
}

/// A room, and who was sent away from it, in order. The time is what the test says.
struct Room {
    seats: WaitingRoom,
    opened: Instant,
    sent_away: Arc<Mutex<Vec<String>>>,
}

impl Room {
    fn new() -> Self {
        let (seats, sent_away) = (WaitingRoom::with_seats(SEATS), Arc::default());
        Self { seats, opened: Instant::now(), sent_away }
    }

    fn at(&self, milliseconds: u64) -> Instant {
        self.opened + Duration::from_millis(milliseconds)
    }

    fn enter(&self, address: &str, name: usize, milliseconds: u64) -> Option<Seat> {
        let (sent_away, name) = (Arc::clone(&self.sent_away), format!("{address} {name}"));
        let send_away = move || sent_away.lock().unwrap().push(name.clone());
        self.seats.enter(address.parse().unwrap(), self.at(milliseconds), send_away)
    }

    fn sent_away(&self) -> Vec<String> {
        std::mem::take(&mut self.sent_away.lock().unwrap())
    }
}

const SHOP: &str = "203.0.113.5";
const SEATS: usize = 64;

/// A shop with sixty tills behind one box: nobody is sent away while there is room.
#[test]
fn passing_a_whole_house_may_come_at_once() {
    let room = Room::new();
    let seats: Vec<Seat> = (0..SEATS).filter_map(|n| room.enter(SHOP, n, 0)).collect();
    assert_eq!((seats.len(), room.sent_away().len()), (SEATS, 0));
    // One more finds no place, and calls again: nobody loses theirs for it.
    assert!(room.enter(SHOP, 99, 1).is_none() && room.enter(SHOP, 99, 49).is_none());
    drop(seats);
    assert!(room.enter(SHOP, 99, 49).is_some() && room.sent_away().is_empty());
}

/// Whoever opens lines by hundreds pushes out their own, the first ones first, and nobody else.
#[test]
fn neutral_one_place_that_takes_many_seats_pushes_nobody_else_out() {
    let room = Room::new();
    let _honest = room.enter("203.0.113.6", 0, 0).unwrap();
    let mut crowd: Vec<_> = (0..SEATS - 1).filter_map(|n| room.enter(SHOP, n, 0)).collect();
    // Those of another address come in at once, in place of the crowd.
    crowd.extend((0..2).filter_map(|n| room.enter("198.51.100.7", n, 10)));
    assert_eq!(room.sent_away(), ["203.0.113.5 0", "203.0.113.5 1"]);
    // The crowd itself waits until its first ones have had their time.
    assert!(room.enter(SHOP, 63, 49).is_none());
    crowd.extend((63..65).filter_map(|n| room.enter(SHOP, n, 50)));
    assert_eq!(room.sent_away(), ["203.0.113.5 2", "203.0.113.5 3"]);
    // A seat that is free pushes nobody out.
    drop(crowd);
    assert!(room.enter(SHOP, 99, 50).is_some() && room.sent_away().is_empty());
}

/// One subscriber has all the addresses of a network of 64 bits, and `::ffff:203.0.113.5` is `203.0.113.5`.
#[test]
fn derived_one_house_with_many_addresses_is_one_place() {
    let of_a_house: fn(usize) -> String = |n| format!("2001:db8:0:1::{n:x}");
    let of_the_shop: fn(usize) -> String = |n| [SHOP, "::ffff:203.0.113.5"][n % 2].to_owned();
    for address in [of_a_house, of_the_shop] {
        let room = Room::new();
        let seats = (0..SEATS).filter_map(|n| room.enter(&address(n), n, 0));
        let _seats: Vec<Seat> = seats.collect();
        assert!(room.enter(&address(201), 201, 0).is_none());
        assert!(room.enter("2001:db8:0:2::1", 0, 0).is_some());
        assert_eq!(room.sent_away(), [format!("{} 0", address(0))]);
    }
}

/// Forty lines of the shop, half of them written `::ffff:203.0.113.5`, are more than the twenty-four of somebody else.
#[test]
fn derived_two_ways_to_write_an_address_are_one_place() {
    let room = Room::new();
    let mut seats: Vec<_> = (0..24).filter_map(|n| room.enter("198.51.100.7", n, 0)).collect();
    seats.extend((0..20).filter_map(|n| room.enter(SHOP, n, 0)));
    seats.extend((20..40).filter_map(|n| room.enter("::ffff:203.0.113.5", n, 0)));
    assert_eq!(seats.len(), SEATS);
    assert!(room.enter("192.0.2.1", 0, 10).is_some());
    assert_eq!(room.sent_away(), ["203.0.113.5 0"]);
}

/// From as many places as there are seats, nobody is a crowd: who comes waits until somebody has had their time. Whoever has said something
/// has longer.
#[test]
fn neutral_those_who_come_from_everywhere_have_their_time_too() {
    let room = Room::new();
    let enter = |n: usize, time| room.enter(&format!("198.51.100.{n}"), n, time);
    let seats: Vec<_> = (0..SEATS).map(|n| enter(n, 0).unwrap()).collect();
    assert!(enter(100, 49).is_none());
    seats[1..].iter().for_each(|seat| seat.is_heard(room.at(49)));
    seats[2..].iter().for_each(|seat| seat.is_heard(room.at(49)));
    let mut next = Vec::new();
    for (sent_away, time) in [(0, 50), (1, 349), (2, 3_049)] {
        assert!(enter(100, time - 1).is_none(), "{time}");
        let seat = enter(100, time).ok_or(time).unwrap();
        assert_eq!(room.sent_away(), [format!("198.51.100.{sent_away} {sent_away}")]);
        // The one who has just come signs too.
        (0..2).for_each(|_| seat.is_heard(room.at(time)));
        next.push(seat);
    }
}

/// Somebody opens lines that say nothing, hundreds a second, from the address of the shop itself. A till that is far and slow, a quarter of a
/// second to say hello and two seconds to sign, keeps its place once it has one, and finds one within a few calls.
#[test]
fn inverse_a_till_comes_in_through_a_flood_from_its_own_address() {
    // Any numbers that do not follow each other: the lines come at no regular pace.
    let mut last = 20_261_227_u64;
    let mut up_to = |most: u64| {
        last = last.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (last >> 33) % most
    };
    for lines_a_second in [50, 300, 1_000] {
        let room = Room::new();
        let (mut mute, mut next_line, mut calls, mut came_in) = (Vec::new(), 0, 0, 0);
        let mut call_at = 1_000;
        let mut seat: Option<Seat> = None;
        for time in 0..60_000 {
            while next_line <= time * 1_000 {
                mute.extend(room.enter(SHOP, 0, time));
                next_line += up_to(2 * 1_000_000 / lines_a_second);
            }
            if time == call_at {
                calls += 1;
                seat = room.enter(SHOP, 1, time);
                call_at += if seat.is_some() { 5_000 } else { 100 + up_to(900) };
            }
            if let Some(till) = &seat {
                match time + 5_000 - call_at {
                    0 | 250 => till.is_heard(room.at(time)),
                    2_250 => (seat, came_in) = (None, came_in + 1),
                    _ => {}
                }
            }
            assert!(!room.sent_away().contains(&format!("{SHOP} 1")), "{lines_a_second}, {time}");
        }
        assert!(came_in >= 6 && calls <= 3 * came_in, "{lines_a_second}: {came_in} in {calls}");
    }
}

/// Strangers of the same house take every place at the door, say nothing, and stay as long as they can. Ana comes in at once.
#[test]
fn breaking_strangers_who_say_nothing_do_not_shut_the_door() {
    let house = House::new("crowd");
    let address = house.echoes();
    let silent: Vec<TcpStream> = (0..40).map(|_| TcpStream::connect(address).unwrap()).collect();
    let asked = Instant::now();
    let mut server = house.call(address, "ana").unwrap();
    server.say("say", b"hello").unwrap();
    assert_eq!(server.hear("said").unwrap(), b"hello");
    assert!(asked.elapsed() < Duration::from_secs(5), "{:?}", asked.elapsed());
    drop(silent);
}

/// Whoever answers hangs up at once, each time: its door is full, or it is a program that does not know us. We try again, and say so in the end.
#[test]
fn inverse_a_door_that_is_full_is_tried_again() {
    let house = House::new("full");
    let (listener, address) = open_port();
    let (sender, calls) = std::sync::mpsc::channel();
    let door = Arc::clone(&house.door);
    thread::spawn(move || {
        for _ in 0..3 {
            drop(listener.accept().unwrap());
            sender.send(()).unwrap();
        }
        let ana = door.let_in(PeerConnection::accept(&listener, &settings()).unwrap());
        ana.unwrap().hang_up().unwrap();
    });
    let server = house.call(address, "ana").unwrap();
    assert_eq!((calls.try_iter().count(), server.hang_up()), (3, Ok(())));
}

/// Ana hears no, and leaves without a word, as a program does that ends with an error. The server does not take it for a line that was cut.
#[test]
fn neutral_who_hears_no_may_leave_without_a_word() {
    let house = House::new("no");
    for says_more in [false, true] {
        let (address, caller) = house.answers_one();
        let mut server = house.call(address, "ana").unwrap();
        let mut ana = caller.join().unwrap().unwrap();
        ana.decline("not on Sunday").unwrap();
        if says_more {
            ana.say("but", b"on Monday").unwrap();
        }
        assert_eq!(server.hear("answer"), Err(CallError::Declined("not on Sunday".to_owned())));
        drop(server);
        // What came after the no may have counted.
        assert_eq!(ana.hang_up().is_err_and(|error| error.is_a_cut()), says_more);
    }
}

/// Half of the public keys would do as a secret one, and somebody who is in the list with their secret key shows it to all.
#[test]
fn breaking_one_key_in_place_of_the_other_is_told_as_such() {
    let house = House::new("swapped");
    for name in ["server", "ana", "ben", "stranger"] {
        let (secret, public) = (
            house.folder.join(format!("{name}.secret")),
            house.folder.join(format!("{name}.public")),
        );
        let told = "this is a secret key: keep it for yourself, and give the public one";
        let expected = CallError::File(format!("{}: {told}", secret.display()));
        assert_eq!(read_person(&secret).err(), Some(expected));
        #[cfg(unix)]
        fs::set_permissions(&public, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        let told = "this is a public key: only the secret one signs";
        let expected = CallError::File(format!("{}: {told}", public.display()));
        assert_eq!(read_secret_key(&public).err(), Some(expected));
    }
}

#[test]
fn breaking_an_address_without_a_port_says_what_is_missing() {
    let house = House::new("port");
    let key = house.key_of("ana");
    let advice = "give an address and a port, as in 203.0.113.7:7100";
    for address in ["127.0.0.1", "my-house.example", "127.0.0.1:http"] {
        let missing = CallError::NoAddress(format!("{address}: {advice}"));
        assert_eq!(refusal(call(address, PURPOSE, &key, &house.server)), missing);
    }
}

/// Another program, or nobody of ours: it says what to look at, and no word of messages that may be lost.
#[test]
fn breaking_who_hangs_up_at_the_door_is_told_apart() {
    let house = House::new("door");
    let (listener, address) = open_port();
    let other = thread::spawn(move || drop(listener.accept().unwrap()));
    let refused = refusal(house.call(address, "ana"));
    assert_eq!(refused, CallError::HungUpAtTheDoor);
    assert!(refused.is_a_cut() && refused.to_string().starts_with("the other end hung up before"));
    other.join().unwrap();
}

/// A program that says `goodbye` by itself would end the call of the other one.
#[test]
fn breaking_the_words_of_the_call_itself_cannot_be_said() {
    let house = House::new("reserved");
    let (address, caller) = house.answers_one();
    let mut server = house.call(address, "ana").unwrap();
    let mut ana = caller.join().unwrap().unwrap();
    for word in ["refused", "declined", "goodbye"] {
        let refused = format!("{word}: this word has a meaning here, take another");
        assert_eq!(server.say(word, b""), Err(CallError::System(refused)));
    }
    server.say("open", b"").unwrap();
    assert_eq!(ana.hear("open").unwrap(), b"");
}

/// Both ends know that the other has heard everything, whoever hangs up first, or both at once.
#[test]
fn passing_a_call_ends_with_a_goodbye_on_both_sides() {
    let house = House::new("goodbye");
    for who_waits in 0..3 {
        let (address, caller) = house.answers_one();
        let mut server = house.call(address, "ana").unwrap();
        let mut ana = caller.join().unwrap().unwrap();
        ana.say("order", b"ten lamps").unwrap();
        let ana = thread::spawn(move || {
            if who_waits == 1 {
                assert_eq!(ana.hear("answer"), Err(CallError::HungUp));
                assert_eq!(ana.hear("answer"), Err(CallError::HungUp), "the second time too");
            }
            ana.hang_up()
        });
        assert_eq!(server.hear("order").unwrap(), b"ten lamps");
        if who_waits == 2 {
            assert_eq!(server.hear("order"), Err(CallError::HungUp));
        }
        assert_eq!((server.hang_up(), ana.join().unwrap()), (Ok(()), Ok(())), "{who_waits}");
    }
}

/// Somebody on the way cuts the line. Neither end takes it for the end of the conversation, and not the one who has just said "sell
/// everything" either.
#[test]
fn breaking_a_call_that_was_cut_is_not_taken_for_its_end() {
    let house = House::new("cut");
    for (hangs_up, cut_later) in [(false, false), (true, false), (true, true)] {
        let (address, caller) = house.answers_one();
        let mut server = house.call(address, "ana").unwrap();
        let ana = caller.join().unwrap().unwrap();
        if cut_later {
            thread::spawn(|| {
                thread::sleep(Duration::from_millis(200)); // our goodbye is on its way, and she never hears it
                drop(ana);
            });
        } else {
            drop(ana);
        }
        let end = if hangs_up {
            server.say("sell", b"everything").ok();
            server.hang_up()
        } else {
            server.hear("order").map(|_| ())
        };
        let end = end.unwrap_err();
        assert!(end.is_a_cut() && !end.is_a_hang_up(), "{end}");
    }
}

/// Linux, macOS and Windows do not say it in the same way.
#[test]
fn derived_a_cut_is_known_on_every_system() {
    let lost = |kind| {
        let operation = SocketOperation::Read;
        CallError::Connection(ConnectionError::Socket { operation, kind })
    };
    for kind in [ErrorKind::ConnectionReset, ErrorKind::ConnectionAborted, ErrorKind::BrokenPipe] {
        assert!(lost(kind).is_a_cut(), "{kind}");
        assert_eq!(lost(kind).to_string(), "the call was cut: what came last may be missing");
    }
    assert!(CallError::Connection(ConnectionError::PeerClosed).is_a_cut());
    assert!(!lost(ErrorKind::PermissionDenied).is_a_cut() && !CallError::Silence.is_a_cut());
}
