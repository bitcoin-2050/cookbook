//! A call between two programs of yours, over TCP: nobody reads it, nobody changes it, and each end knows who is at the other.
//!
//! The channel of `p2p` encrypts, but does not say with whom. Each call has a number, that both ends see, and that differs as soon as
//! somebody stands between them. So each end signs that number with its key: a signature is worth nothing in another call.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::{self, Display};
use std::fs;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv6Addr, SocketAddr, TcpListener, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_p2p::command::CommandName;
use bitcoin2050_p2p::connection::{
    ConnectionError, ConnectionSettings, PeerConnection, SocketOperation,
};
use bitcoin2050_p2p::message::{MessageFrame, NetworkMessage};
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::transport::TransportKind;
use bitcoin2050_p521_schnorr::{PUBLIC_KEY_BYTES, PublicKey, SIGNATURE_BYTES, SecretKey};
use bitcoin2050_primitives::hex;

use crate::keys::{self, make_keys, read_public_key};
use crate::signing::as_it_is;

/// What one message may hold. Cut what is larger in pieces.
pub const MOST_BYTES: usize = 1 << 20;
/// How long the other end may take to say who they are.
const TIME_TO_SAY_WHO: Duration = Duration::from_secs(10);
/// How long one message may take, unless `set_patience` says otherwise.
const PATIENCE: Duration = Duration::from_secs(60);
/// How many people `serve` talks with at once. Each call takes a file of the system: for more, give your program more of them
/// (`ulimit -n`, or `LimitNOFILE` in a service).
pub const MOST_PEOPLE: usize = 256;
/// How many callers may be at the door, who have not said who they are yet. They take two files each.
pub const MOST_STRANGERS: usize = if cfg!(test) { 16 } else { 64 };
/// How long a stranger is sure of their place: until their first bytes, which come with the call; then until their hello, from the other
/// end of the world; then until they have signed. After that, they keep it as long as nobody needs it.
const SURE_OF_THEIR_PLACE_MS: [u64; 3] = [50, 300, 3_000];
/// When there is no place at the door, how long until we call again, each time.
const PAUSES_BETWEEN_CALLS_MS: [u64; 8] = [100, 200, 400, 800, 1_000, 1_000, 1_000, 1_000];

/// Signed in front of the number of the call. The two differ, so that nobody sends our own signature back to us.
const WHO_ANSWERS: &[u8] = b"known-peer v1, the one who answers: ";
const WHO_CALLS: &[u8] = b"known-peer v1, the one who calls: ";
/// The words of a call itself: no, to who may not come in; no, to what was asked; and the last one.
const REFUSED: &str = "refused";
const DECLINED: &str = "declined";
const GOODBYE: &str = "goodbye";
const OUR_WORDS: [&str; 3] = [REFUSED, DECLINED, GOODBYE];
/// In front of each of our words: `block` or `ping` alone have a meaning for the crate.
const OURS: &str = "x-";

/// Somebody, and the key that proves it is them.
#[derive(Clone)]
pub struct Person {
    pub name: String,
    pub key: PublicKey,
}

/// A call to somebody whose key was checked.
pub struct KnownPeer {
    pub person: Person,
    connection: PeerConnection,
    patience: Duration,
    /// The last thing that we said was no.
    has_declined: bool,
    /// We have said goodbye.
    is_ending: bool,
    /// They have said it.
    is_over: bool,
}

impl KnownPeer {
    fn who_came_in(person: Person, connection: PeerConnection) -> Self {
        let (has_declined, is_ending, is_over) = (false, false, false);
        Self { person, connection, patience: PATIENCE, has_declined, is_ending, is_over }
    }
}

/// Calls the program at `address`, `203.0.113.7:7100` or `my-house.example:7100`, and goes no further unless `expected` answers.
///
/// `purpose` is the name of your program. Both ends give the same, so that a call to one program is worth nothing in another.
///
/// When too many call at the same time, it calls again, for some seconds.
pub fn call(
    address: &str,
    purpose: &str,
    own_key: &SecretKey,
    expected: &Person,
) -> Result<KnownPeer, CallError> {
    let addresses = addresses_of(address)?;
    let end = Instant::now() + TIME_TO_SAY_WHO;
    let call = || {
        call_once(&addresses, end, purpose, own_key, expected).map_err(|error| {
            // Nothing that counts was said yet: nothing is lost.
            if error.is_a_cut() { CallError::HungUpAtTheDoor } else { error }
        })
    };
    let mut outcome = call();
    for pause in PAUSES_BETWEEN_CALLS_MS {
        let pause = a_part_of(Duration::from_millis(pause));
        let is_full = matches!(outcome, Err(CallError::HungUpAtTheDoor));
        if !is_full || Instant::now() + pause >= end {
            break;
        }
        thread::sleep(pause);
        outcome = match call() {
            // Nobody answers any more: how they hung up says more about it.
            Err(CallError::Connection(_) | CallError::Silence) => break,
            next => next,
        };
    }
    outcome
}

/// Those who found the door full together do not come back together.
fn a_part_of(pause: Duration) -> Duration {
    let mut random = [0];
    getrandom::fill(&mut random).ok(); // without it, this is a pause all the same
    pause.mul_f32(0.5 + f32::from(random[0]) / 512.0)
}

fn call_once(
    addresses: &[SocketAddr],
    end: Instant,
    purpose: &str,
    own_key: &SecretKey,
    expected: &Person,
) -> Result<KnownPeer, CallError> {
    let mut connection = connect(addresses, end)?;
    connection.set_deadline(Some(end));
    let session = open_session(&mut connection, || ())?;

    // The other end goes first: we say who we are to nobody else.
    let proof = hear_word(&mut connection, "proof")?;
    let is_expected = expected.key.verify(&text_to_sign(WHO_ANSWERS, &session, purpose), &proof);
    is_expected.map_err(|_| CallError::SomebodyElse(expected.name.clone()))?;

    let signature = sign(own_key, &text_to_sign(WHO_CALLS, &session, purpose))?;
    let own_proof = [&own_key.public_key().to_bytes()[..], &signature].concat();
    say_word(&mut connection, "caller", &own_proof)?;
    hear_word(&mut connection, "welcome")?;
    Ok(KnownPeer::who_came_in(expected.clone(), connection))
}

/// The side that is called: its own key, and who may come in.
pub struct Door {
    purpose: String,
    own_key: SecretKey,
    people: People,
}

impl Door {
    pub fn new(purpose: &str, own_key: SecretKey, people: People) -> Self {
        Self { purpose: purpose.to_owned(), own_key, people }
    }

    /// Lets the caller in if they are in the list. Nothing of what they ask is heard before the last line of this.
    pub fn let_in(&self, connection: PeerConnection) -> Result<KnownPeer, CallError> {
        self.let_in_from(connection, || ())
    }

    /// The same, for somebody who wants to know each time that the caller `is_heard`.
    fn let_in_from(
        &self,
        mut connection: PeerConnection,
        is_heard: impl Fn(),
    ) -> Result<KnownPeer, CallError> {
        connection.set_deadline(Some(Instant::now() + TIME_TO_SAY_WHO));
        let session = open_session(&mut connection, is_heard)?;
        let own_proof = sign(&self.own_key, &text_to_sign(WHO_ANSWERS, &session, &self.purpose))?;
        say_word(&mut connection, "proof", &own_proof)?;

        let caller = hear_word(&mut connection, "caller")?;
        match self.who_signed(&caller, &session) {
            Ok(person) => {
                say_word(&mut connection, "welcome", b"")?;
                Ok(KnownPeer::who_came_in(person, connection))
            }
            // Our own disk fails: that is no verdict on them. They are hung up on, and call again.
            Err(failure @ (CallError::File(_) | CallError::System(_))) => Err(failure),
            Err(refusal) => {
                // They learn that they are refused, and not why: the reason is for our own eyes.
                say_word(&mut connection, REFUSED, b"")?;
                connection.shutdown()?;
                Err(refusal)
            }
        }
    }

    fn who_signed(&self, proof: &[u8], session: &[u8]) -> Result<Person, CallError> {
        let (key, signature) =
            proof.split_first_chunk::<PUBLIC_KEY_BYTES>().ok_or(CallError::NotInTheList)?;
        let person = self.people.who_has(key)?.ok_or(CallError::NotInTheList)?;
        let signed = text_to_sign(WHO_CALLS, session, &self.purpose);
        match person.key.verify(&signed, signature) {
            Ok(()) => Ok(person),
            Err(_) => Err(CallError::NotSignedBy(person.name)),
        }
    }

    /// Whether this person may still come in. Ask it now and then when a call lasts for hours: their key may be gone since.
    pub fn still_lets_in(&self, person: &Person) -> Result<bool, CallError> {
        Ok(self.people.who_has(&person.key.to_bytes())?.is_some())
    }
}

/// Takes calls for ever, a thread for each. `work` is given those who are let in, and why the others are not. Whoever says nothing
/// keeps nobody waiting.
pub fn serve(
    listener: &TcpListener,
    door: &Arc<Door>,
    work: impl Fn(SocketAddr, Result<KnownPeer, CallError>) + Send + Sync + 'static,
) -> ! {
    let work = Arc::new(work);
    let strangers = WaitingRoom::with_seats(MOST_STRANGERS);
    let house = Arc::new(());
    loop {
        let accepted = PeerConnection::accept(listener, &settings())
            .and_then(|connection| Ok((connection.peer_address()?, connection)));
        let (address, connection) = match accepted {
            Ok(accepted) => accepted,
            Err(error) => {
                if has_no_file_left(&error) {
                    strangers.send_one_away(Instant::now());
                }
                thread::sleep(Duration::from_millis(10)); // or they have hung up already
                continue;
            }
        };
        if Arc::strong_count(&house) > MOST_PEOPLE {
            continue; // the people who are in fill the house: this one calls again later
        }
        let closer = connection.closer();
        let send_away = move || _ = closer.close().ok();
        let Some(seat) = strangers.enter(address.ip(), Instant::now(), send_away) else {
            continue;
        };
        let (door, work, house) = (Arc::clone(door), Arc::clone(&work), Arc::downgrade(&house));
        let thread = thread::Builder::new().spawn(move || {
            let caller = door.let_in_from(connection, || seat.is_heard(Instant::now()));
            let is_in = if caller.is_ok() { house.upgrade() } else { None };
            drop(seat); // no longer a stranger
            work(address, caller.map_err(CallError::of_a_stranger));
            drop(is_in);
        });
        if thread.is_err() {
            thread::sleep(Duration::from_millis(10)); // the system has no thread left: this one is let go too
        }
    }
}

/// Apart from this, a call that cannot be taken is one whose caller has gone.
fn has_no_file_left(error: &ConnectionError) -> bool {
    let ConnectionError::Socket { operation: SocketOperation::Accept, kind } = error else {
        return false;
    };
    *kind != ErrorKind::ConnectionAborted
}

/// Those who have not said who they are yet. Each is sure of their place for a moment. When there is none left, whoever stays beyond it
/// gives theirs up to the one who comes, and first those of the address that has the most of them. So who opens lines by hundreds and says
/// nothing pushes out their own, and a whole shop may call at the same second from behind one box.
#[derive(Clone)]
pub struct WaitingRoom(Arc<Mutex<Waiting>>);

struct Waiting {
    seats: usize,
    strangers: Vec<Stranger>,
    /// How many came in all: each has a number.
    came: u64,
}

struct Stranger {
    number: u64,
    place: IpAddr,
    /// When we heard them for the last time, or when they came.
    since: Instant,
    /// How many times we heard them.
    heard: usize,
    send_away: Box<dyn Fn() + Send>,
}

/// It is free once this goes.
pub struct Seat {
    room: WaitingRoom,
    number: u64,
}

impl WaitingRoom {
    pub fn with_seats(seats: usize) -> Self {
        Self(Arc::new(Mutex::new(Waiting { seats, strangers: Vec::new(), came: 0 })))
    }

    /// Gives a seat, if there is one or if somebody must give theirs up: `send_away` closes the line of this stranger, the day when it
    /// is their turn.
    pub fn enter(
        &self,
        address: IpAddr,
        now: Instant,
        send_away: impl Fn() + Send + 'static,
    ) -> Option<Seat> {
        let place = match address.to_canonical() {
            // One subscriber has all the addresses that share these first 64 bits.
            IpAddr::V6(address) => Ipv6Addr::from_bits(address.to_bits() >> 64 << 64).into(),
            address @ IpAddr::V4(_) => address,
        };
        let mut waiting = self.lock();
        if waiting.strangers.len() >= waiting.seats {
            let last = waiting.who_gives_way_to(place, now)?;
            (waiting.strangers.remove(last).send_away)();
        }
        waiting.came += 1;
        let number = waiting.came;
        let send_away = Box::new(send_away);
        waiting.strangers.push(Stranger { number, place, since: now, heard: 0, send_away });
        Some(Seat { room: self.clone(), number })
    }

    /// The system has no room left for one more, and a caller waits.
    fn send_one_away(&self, now: Instant) {
        let mut waiting = self.lock();
        if let Some(last) = waiting.who_gives_way_to(Ipv6Addr::UNSPECIFIED.into(), now) {
            (waiting.strangers.remove(last).send_away)();
        }
    }

    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Waiting {
    fn seats_of(&self, place: IpAddr) -> usize {
        self.strangers.iter().filter(|other| other.place == place).count()
    }

    /// Somebody whose time is over, or whose address has many more seats than `place`. Of those, the one who has used the most of their time,
    /// counted as many times as their address has seats.
    fn who_gives_way_to(&self, place: IpAddr, now: Instant) -> Option<usize> {
        let seats_there = self.seats_of(place);
        let candidates = self.strangers.iter().enumerate().filter_map(|(index, stranger)| {
            let (seats, time_used) = (self.seats_of(stranger.place), stranger.time_used(now));
            let may_go = time_used >= 1.0 || seats > seats_there + 1;
            let seats = f64::from(u32::try_from(seats).unwrap_or(u32::MAX));
            may_go.then_some((index, time_used * seats))
        });
        // Of two who are equal, the one who came first.
        candidates.rev().max_by(|(_, one), (_, other)| one.total_cmp(other)).map(|(index, _)| index)
    }
}

impl Stranger {
    /// 1 when the time that they are sure of is over.
    fn time_used(&self, now: Instant) -> f64 {
        let last = SURE_OF_THEIR_PLACE_MS.len() - 1;
        let sure_for = Duration::from_millis(SURE_OF_THEIR_PLACE_MS[self.heard.min(last)]);
        now.saturating_duration_since(self.since).div_duration_f64(sure_for)
    }
}

impl Seat {
    /// They have just said what comes next in our language: each time, they have longer for the rest.
    pub fn is_heard(&self, now: Instant) {
        let mut waiting = self.room.lock();
        let us = waiting.strangers.iter_mut().find(|stranger| stranger.number == self.number);
        if let Some(stranger) = us {
            (stranger.since, stranger.heard) = (now, stranger.heard + 1);
        }
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.room.lock().strangers.retain(|stranger| stranger.number != self.number);
    }
}

impl KnownPeer {
    /// Sends a word of ten letters at most, and bytes.
    pub fn say(&mut self, word: &str, bytes: &[u8]) -> Result<(), CallError> {
        if OUR_WORDS.contains(&word) {
            return Err(CallError::System(format!(
                "{word}: this word has a meaning here, take another"
            )));
        }
        self.has_declined = false;
        self.say_ours(word, bytes)
    }

    fn say_ours(&mut self, word: &str, bytes: &[u8]) -> Result<(), CallError> {
        self.connection.set_deadline(Some(Instant::now() + self.patience));
        self.is_ending |= word == GOODBYE;
        say_word(&mut self.connection, word, bytes)
    }

    /// Waits for this word, and gives the bytes that came with it.
    pub fn hear(&mut self, expected: &str) -> Result<Vec<u8>, CallError> {
        let (word, bytes) = self.hear_any()?;
        if word != expected {
            return Err(CallError::AnotherWord { heard: word, expected: expected.to_owned() });
        }
        Ok(bytes)
    }

    /// The next word, whatever it is.
    pub fn hear_any(&mut self) -> Result<(String, Vec<u8>), CallError> {
        self.hear_before(Instant::now() + self.patience)
    }

    /// The next word, if it comes in this time. `None` when nothing whole came in this time: what has begun to come is kept for the next turn.
    pub fn hear_within(&mut self, time: Duration) -> Result<Option<(String, Vec<u8>)>, CallError> {
        match self.hear_before(Instant::now() + time) {
            Ok(heard) => Ok(Some(heard)),
            Err(CallError::Silence) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn hear_before(&mut self, end: Instant) -> Result<(String, Vec<u8>), CallError> {
        if self.is_over {
            return Err(CallError::HungUp);
        }
        self.connection.set_deadline(Some(end));
        let heard = hear_any(&mut self.connection);
        if heard == Err(CallError::HungUp) {
            self.is_over = true;
            if !self.is_ending {
                self.say_ours(GOODBYE, b"").ok(); // they wait for ours, unless they are gone
            }
        }
        heard
    }

    /// Says no to what was asked, and why. It ends the `hear` of the other end with these words.
    pub fn decline(&mut self, reason: &str) -> Result<(), CallError> {
        self.has_declined = true;
        self.say_ours(DECLINED, reason.as_bytes())
    }

    /// How long one message may take from now on.
    pub fn set_patience(&mut self, patience: Duration) {
        self.patience = patience;
    }

    /// Says goodbye, waits for that of the other end, and hangs up. Everything that we said has come to them, and nobody has cut the end
    /// of it. What they were saying meanwhile is not kept: `hear` it before, if it counts. The same goes for them, when both hang up at the
    /// same time. An error says that the call was cut, and that our last messages may be lost.
    pub fn hang_up(self) -> Result<(), CallError> {
        let has_declined = self.has_declined;
        match self.say_goodbye() {
            // Who hears no often leaves without a word. If it was lost on the way, nobody takes it for a yes.
            Err(error) if has_declined && error.is_a_cut() => Ok(()),
            outcome => outcome,
        }
    }

    fn say_goodbye(mut self) -> Result<(), CallError> {
        if !self.is_over {
            self.say_ours(GOODBYE, b"")?;
            loop {
                match self.hear_any() {
                    Err(CallError::HungUp) => break,
                    // They had said something more before they heard us.
                    Ok(_) | Err(CallError::Declined(_)) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        match self.connection.shutdown().map_err(CallError::from) {
            Err(error) if !error.is_a_cut() => Err(error),
            _ => Ok(()), // both have said goodbye: whoever closes first
        }
    }
}

fn settings() -> ConnectionSettings {
    // The network has a meaning for nodes alone. Both ends must give the same.
    ConnectionSettings::new(Network::Mainnet, PATIENCE)
}

/// `203.0.113.7:7100`, or a name: `my-house.example:7100`.
fn addresses_of(address: &str) -> Result<Vec<SocketAddr>, CallError> {
    let not_found = |reason: &dyn Display| CallError::NoAddress(format!("{address}: {reason}"));
    let found: Vec<_> = address
        .to_socket_addrs()
        .map_err(|error| match error.kind() {
            ErrorKind::InvalidInput => {
                not_found(&"give an address and a port, as in 203.0.113.7:7100")
            }
            _ => not_found(&error),
        })?
        .collect();
    if found.is_empty() { Err(not_found(&"no computer has this name")) } else { Ok(found) }
}

/// The first address that answers. Without any, why the last one did not.
fn connect(addresses: &[SocketAddr], end: Instant) -> Result<PeerConnection, CallError> {
    let mut outcome = Err(CallError::Silence);
    for address in addresses {
        let connect_timeout = end.saturating_duration_since(Instant::now());
        if connect_timeout.is_zero() {
            break;
        }
        let settings = ConnectionSettings { connect_timeout, ..settings() };
        outcome = PeerConnection::connect(*address, &settings, TransportKind::V2Encrypted)
            .map_err(CallError::from);
        if outcome.is_ok() {
            break;
        }
    }
    outcome
}

/// The number of this call: both ends made it together, and it never comes twice.
fn open_session(
    connection: &mut PeerConnection,
    is_heard: impl Fn(),
) -> Result<Vec<u8>, CallError> {
    // The keys of the call are made once both ends have spoken.
    say_word(connection, "hello", b"")?;
    connection.flush()?;
    is_heard();
    let session = connection.session_id().ok_or(CallError::NotEncrypted)?;
    hear_word(connection, "hello")?;
    is_heard();
    Ok(session.as_bytes().to_vec())
}

fn text_to_sign(role: &[u8], session: &[u8], purpose: &str) -> Vec<u8> {
    [role, session, purpose.as_bytes()].concat()
}

fn sign(key: &SecretKey, text: &[u8]) -> Result<[u8; SIGNATURE_BYTES], CallError> {
    let mut auxiliary = [0; 32]; // fresh for each signature
    getrandom::fill(&mut auxiliary).map_err(|error| CallError::System(error.to_string()))?;
    key.sign(text, &auxiliary).map_err(|error| CallError::System(error.to_string()))
}

fn say_word(connection: &mut PeerConnection, word: &str, bytes: &[u8]) -> Result<(), CallError> {
    if bytes.len() > MOST_BYTES {
        return Err(CallError::TooLong(bytes.len()));
    }
    let command = CommandName::from_text(&format!("{OURS}{word}"))
        .map_err(|error| CallError::System(format!("{word}: {error}")))?;
    Ok(connection.send_frame(&MessageFrame { command, payload: bytes.to_vec() })?)
}

fn hear_word(connection: &mut PeerConnection, expected: &str) -> Result<Vec<u8>, CallError> {
    let (word, bytes) = hear_any(connection)?;
    if word != expected {
        return Err(CallError::AnotherWord { heard: word, expected: expected.to_owned() });
    }
    Ok(bytes)
}

fn hear_any(connection: &mut PeerConnection) -> Result<(String, Vec<u8>), CallError> {
    let NetworkMessage::Unknown(frame) = connection.receive()? else {
        return Err(CallError::NotOurs);
    };
    let word = frame.command.as_text().strip_prefix(OURS).ok_or(CallError::NotOurs)?;
    match word {
        _ if frame.payload.len() > MOST_BYTES => Err(CallError::TooLong(frame.payload.len())),
        REFUSED => Err(CallError::Refused),
        DECLINED => Err(CallError::Declined(readable(&frame.payload))),
        GOODBYE => Err(CallError::HungUp),
        word => Ok((word.to_owned(), frame.payload)),
    }
}

/// Some characters move the cursor, or erase the screen, and others make a text show what it does not say: nobody does that from the other end.
pub fn readable(text: &[u8]) -> String {
    let ends_a_line =
        |letter: char| letter.is_control() || matches!(letter, '\u{2028}' | '\u{2029}');
    as_it_is(&String::from_utf8_lossy(text).replace(ends_a_line, " "))
}

/// Those who may come in: a folder with one public key for each, `ana.public` for Ana. It is read again at each call, so a file added or
/// removed counts at once.
pub struct People {
    folder: PathBuf,
}

impl People {
    /// Reads the folder once, so that a file that is no key is seen now, and not the day when somebody is kept out.
    pub fn in_folder(folder: &Path) -> Result<Self, CallError> {
        let people = Self { folder: folder.to_owned() };
        for path in people.files()? {
            read_person(&path)?;
        }
        Ok(people)
    }

    fn who_has(&self, key: &[u8; PUBLIC_KEY_BYTES]) -> Result<Option<Person>, CallError> {
        let people = self.files()?.into_iter().filter_map(|path| read_person(&path).ok());
        Ok(people.into_iter().find(|person| person.key.to_bytes() == *key))
    }

    fn files(&self) -> Result<Vec<PathBuf>, CallError> {
        let in_folder = |error| in_file(&self.folder, &error);
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.folder).map_err(in_folder)? {
            let path = entry.map_err(in_folder)?.path();
            if path.extension().is_some_and(|ending| ending == "public") {
                files.push(path);
            }
        }
        files.sort();
        Ok(files)
    }
}

/// Makes the two keys of somebody: `<name>.secret`, which stays on their computer and that they alone can read, and `<name>.public`, for
/// the others. It never writes over a file.
pub fn new_keys(name: &str) -> Result<Person, CallError> {
    let public = PathBuf::from(format!("{name}.public"));
    let made = make_keys(Path::new(&format!("{name}.secret")), &public);
    made.map_err(|error| CallError::File(error.to_string()))?;
    read_person(&public)
}

/// A key came by mail, and somebody may have changed it on the way: read these digits to each other by telephone.
pub fn digits_of(key: &PublicKey) -> String {
    let digits = hex::encode(&key.to_bytes()[PUBLIC_KEY_BYTES - 16..]);
    digits.as_bytes().chunks(4).map(String::from_utf8_lossy).collect::<Vec<_>>().join(" ")
}

pub fn read_secret_key(path: &Path) -> Result<SecretKey, CallError> {
    #[cfg(unix)]
    {
        let metadata = fs::metadata(path).map_err(|error| in_file(path, &error))?;
        if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o077 != 0 {
            let advice = format!("others can read this key: chmod 600 {}", path.display());
            return Err(in_file(path, &advice));
        }
    }
    keys::read_secret_key(path).map_err(CallError::File)
}

/// `ana.public` is the key of `ana`.
pub fn read_person(path: &Path) -> Result<Person, CallError> {
    let key = read_public_key(path).map_err(CallError::File)?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    Ok(Person { name: readable(name.as_bytes()), key })
}

fn in_file(path: &Path, error: &dyn Display) -> CallError {
    CallError::File(format!("{}: {error}", path.display()))
}

/// Why a call ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// The one who answers does not have the key that we expect: another program, or somebody in the middle.
    SomebodyElse(String),
    /// The caller has a key that is not in the folder.
    NotInTheList,
    /// The caller shows the key of this person, and a signature that is not theirs, or that was made for another call.
    NotSignedBy(String),
    /// The other end has said goodbye: nothing more will come.
    HungUp,
    /// It answered, and hung up before the call began: its door is full, or it is another program.
    HungUpAtTheDoor,
    /// For the one who answers: a caller who hung up at our door, or whose place was needed.
    GoneBeforeTheirName,
    /// The other end does not let us in.
    Refused,
    /// The other end says no to what we asked, and why.
    Declined(String),
    /// The caller speaks the older protocol, that anybody reads.
    NotEncrypted,
    /// This is not a program of ours: a node, for example.
    NotOurs,
    AnotherWord {
        heard: String,
        expected: String,
    },
    TooLong(usize),
    Silence,
    NoAddress(String),
    Connection(ConnectionError),
    File(String),
    System(String),
}

impl Display for CallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SomebodyElse(name) => write!(
                formatter,
                "this is not {name}: another program answers here, or somebody stands in the middle"
            ),
            Self::NotInTheList => formatter.write_str("refused: nobody in the list has this key"),
            Self::NotSignedBy(name) => {
                write!(formatter, "refused: somebody shows the key of {name}, and cannot sign")
            }
            Self::HungUp => formatter.write_str("the other end has hung up"),
            Self::Refused => formatter.write_str(
                "the other end does not let us in: is our public key in its folder, and is it the same program?",
            ),
            Self::Declined(reason) => write!(formatter, "the other end says no: {reason}"),
            Self::NotEncrypted => formatter.write_str("refused: this call is not encrypted"),
            Self::NotOurs => formatter.write_str("the other end is not a program of ours"),
            Self::AnotherWord { heard, expected } => {
                write!(formatter, "the other end said {heard:?} instead of {expected:?}")
            }
            Self::TooLong(bytes) => {
                write!(formatter, "a message of {bytes} bytes: {MOST_BYTES} at most, cut it in pieces")
            }
            Self::Silence => formatter.write_str("the other end says nothing any more"),
            Self::HungUpAtTheDoor => formatter.write_str(
                "the other end hung up before the call began: too many call it at once, or it is another program. Is it the right address?",
            ),
            Self::GoneBeforeTheirName => formatter
                .write_str("they left without saying who they are, or their place was needed"),
            cut if cut.is_a_cut() => {
                formatter.write_str("the call was cut: what came last may be missing")
            }
            Self::Connection(ConnectionError::Transport(error)) => {
                write!(
                    formatter,
                    "refused: this was changed on the way, or was not made for this call ({error})"
                )
            }
            Self::Connection(error) => write!(formatter, "{error}"),
            Self::NoAddress(text) | Self::File(text) | Self::System(text) => {
                formatter.write_str(text)
            }
        }
    }
}

impl Error for CallError {}

impl CallError {
    /// A stranger who leaves takes no message away.
    fn of_a_stranger(self) -> Self {
        if self.is_a_cut() { Self::GoneBeforeTheirName } else { self }
    }

    /// Whether the other end has said goodbye, as at the end of any conversation.
    pub fn is_a_hang_up(&self) -> bool {
        matches!(self, Self::HungUp)
    }

    /// Whether the call has ended without a goodbye: their program was stopped, or somebody on the way has cut the line.
    pub fn is_a_cut(&self) -> bool {
        match self {
            Self::Connection(ConnectionError::PeerClosed)
            | Self::HungUpAtTheDoor
            | Self::GoneBeforeTheirName => true,
            Self::Connection(ConnectionError::Socket { kind, .. }) => {
                // Each system has its own word for it.
                let words = [
                    ErrorKind::ConnectionReset,
                    ErrorKind::ConnectionAborted,
                    ErrorKind::BrokenPipe,
                ];
                words.contains(kind)
            }
            _ => false,
        }
    }
}

impl From<ConnectionError> for CallError {
    fn from(error: ConnectionError) -> Self {
        match error {
            ConnectionError::DeadlinePassed => Self::Silence,
            error if error.is_read_timeout() => Self::Silence,
            error => Self::Connection(error),
        }
    }
}
