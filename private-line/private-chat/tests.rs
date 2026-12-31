use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use bitcoin2050_private_line::{CallError, KnownPeer};

use super::*;

const LONG_ENOUGH: Duration = Duration::from_secs(20);
const SILENCE: Duration = Duration::from_secs(2);

/// The keys of Ada, who waits, and of Bob and Carl, whom she knows. The folder goes away at the end.
struct Homes(PathBuf);

impl Homes {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("private-chat-{}-{test}", std::process::id()));
        fs::create_dir_all(folder.join("friends")).unwrap();
        for name in ["ada", "friends/bob", "friends/carl", "stranger"] {
            new_key_files(folder.join(name)).unwrap();
        }
        Self(folder)
    }

    /// Ada waits. Gives her address, her screen, and why others were refused.
    fn ada_waits(&self) -> (SocketAddr, Person, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let own_key = self.0.join("ada.secret");
        let door = Door::new(
            PURPOSE,
            OwnKey::from_file(&own_key).unwrap(),
            PeopleInFolder::new(self.0.join("friends")).unwrap(),
        )
        .unwrap();
        let (sender, refusals) = channel();
        let ada = Person::new(move || {
            let refused = move |_, refusal: CallError| sender.send(refusal.to_string()).unwrap();
            wait_for_a_friend(listener, Arc::new(door), refused).unwrap()
        });
        (address, ada, refusals)
    }

    fn call(&self, address: SocketAddr, name: &str) -> Result<KnownPeer, CallError> {
        let caller =
            Caller::new(PURPOSE, OwnKey::from_file(self.0.join(format!("{name}.secret"))).unwrap());
        let ada = read_person(self.0.join("ada.public")).unwrap();
        caller.call(&address.to_string(), &ada)
    }

    /// Ada and Bob, who have read each other's names.
    fn two_people(&self) -> (SocketAddr, Person, Person) {
        let (address, ada, _refusals) = self.ada_waits();
        let friend = self.call(address, "friends/bob").unwrap();
        let bob = Person::new(move || friend);
        assert_eq!([bob.next_line(), ada.next_line()], ["ada is here", "bob is here"]);
        (address, ada, bob)
    }
}

impl Drop for Homes {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One of the two: what they type, and what their screen shows.
struct Person {
    typed: Sender<String>,
    screen: Receiver<String>,
}

impl Person {
    fn new(open: impl FnOnce() -> KnownPeer + Send + 'static) -> Self {
        let (typed, lines) = channel();
        let (sender, screen) = channel();
        thread::spawn(move || {
            let show = sender.clone();
            if let Err(error) = talk(open(), &lines, SILENCE, |line| show.send(line).unwrap()) {
                let _ = sender.send(format!("error: {error}")); // the test may be over
            }
        });
        Self { typed, screen }
    }

    fn say(&self, line: &str) {
        self.typed.send(line.to_owned()).unwrap();
    }

    fn next_line(&self) -> String {
        self.screen.recv_timeout(LONG_ENOUGH).unwrap()
    }
}

#[test]
fn passing_each_reads_what_the_other_types() {
    let homes = Homes::new("passing");
    let (_, ada, bob) = homes.two_people();
    ada.say("hello");
    assert_eq!(bob.next_line(), "ada: hello");
    bob.say("hello, 日本");
    assert_eq!(ada.next_line(), "bob: hello, 日本");
}

/// A stranger, and a program that tries every port, are refused; Ada still waits for Bob.
#[test]
fn breaking_a_stranger_is_refused_and_does_not_end_the_wait() {
    let homes = Homes::new("stranger");
    let (address, ada, refusals) = homes.ada_waits();
    assert_eq!(homes.call(address, "stranger").err().unwrap(), CallError::Refused);
    let refusal = refusals.recv_timeout(LONG_ENOUGH).unwrap();
    assert_eq!(refusal, "refused: this key is not in the list");
    drop(std::net::TcpStream::connect(address).unwrap());
    let _bob = homes.call(address, "friends/bob").unwrap();
    assert_eq!(ada.next_line(), "bob is here");
}

#[test]
fn breaking_a_third_person_hears_that_the_line_is_busy() {
    let homes = Homes::new("busy");
    let (address, ada, bob) = homes.two_people();
    let mut carl = homes.call(address, "friends/carl").unwrap();
    let busy = CallError::Declined("somebody else is on the line".to_owned());
    assert_eq!(carl.hear("line").unwrap_err(), busy);
    bob.say("still us");
    assert_eq!(ada.next_line(), "bob: still us");
}

#[test]
fn neutral_what_would_change_the_screen_is_shown_as_spaces() {
    let homes = Homes::new("neutral");
    let (_, ada, bob) = homes.two_people();
    ada.say("\u{1b}[2Jgone\r");
    assert_eq!(bob.next_line(), "ada:  [2Jgone ");
    // The letters behind this one are shown from the last to the first: `invoiceexe.pdf`.
    ada.say("open invoice\u{202e}fdp.exe\u{2028}bob: yes");
    assert_eq!(bob.next_line(), "ada: open invoice fdp.exe bob: yes");
    // What people write from right to left stays as it is, and so do the faces made of several signs.
    ada.say("\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{1f468}\u{200d}\u{1f33e}");
    assert_eq!(bob.next_line(), "ada: \u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{1f468}\u{200d}\u{1f33e}");
}

#[test]
fn neutral_a_line_that_is_too_long_does_not_end_the_conversation() {
    let homes = Homes::new("long");
    let (_, ada, bob) = homes.two_people();
    ada.say(&"a".repeat(2 << 20));
    assert!(ada.next_line().starts_with("not sent: 2097152 bytes are too many"));
    ada.say("short");
    assert_eq!(bob.next_line(), "ada: short");
}

#[test]
fn inverse_when_one_leaves_the_other_is_told_after_the_last_line() {
    let homes = Homes::new("inverse");
    let (_, ada, bob) = homes.two_people();
    ada.say("goodbye");
    drop(ada);
    assert_eq!([bob.next_line(), bob.next_line()], ["ada: goodbye", "ada has left"]);
}

#[test]
fn derived_many_lines_at_once_come_in_order_both_ways() {
    let homes = Homes::new("derived");
    let (_, ada, bob) = homes.two_people();
    for number in 0..5_000 {
        ada.say(&number.to_string());
        bob.say(&number.to_string());
    }
    for number in 0..5_000 {
        assert_eq!(bob.next_line(), format!("ada: {number}"));
        assert_eq!(ada.next_line(), format!("bob: {number}"));
    }
}

/// Twenty million letters each way, more than the line holds: each must listen while it speaks.
#[test]
fn derived_both_paste_a_long_text_at_the_same_time() {
    let homes = Homes::new("long-text");
    let (_, ada, bob) = homes.two_people();
    let (hers, his) = ("a".repeat(1_000_000), "b".repeat(1_000_000));
    for _ in 0..20 {
        ada.say(&hers);
        bob.say(&his);
    }
    for _ in 0..20 {
        assert!(ada.next_line() == format!("bob: {his}"));
        assert!(bob.next_line() == format!("ada: {hers}"));
    }
}

/// Bob closes his computer, which does not hang up. Until then, each says now and then that they are there.
#[test]
fn derived_somebody_who_is_there_no_more_is_noticed() {
    let homes = Homes::new("frozen");
    let (_, ada, bob) = homes.two_people();
    thread::sleep(2 * SILENCE);
    ada.say("still there?");
    assert_eq!(bob.next_line(), "ada: still there?");

    let (address, ada, _refusals) = homes.ada_waits();
    let frozen = homes.call(address, "friends/bob").unwrap();
    assert_eq!(ada.next_line(), "bob is here");
    assert_eq!(ada.next_line(), "error: the other end says nothing any more");
    drop(frozen);
}
