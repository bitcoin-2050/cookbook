use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_private_line::{CallError, Caller, KnownPeer, OwnKey};

use super::*;
use crate::switch::NotDone;
use crate::switch::{TIME_TO_ORDER, ask_within};

const LONG_ENOUGH: Duration = Duration::from_secs(40);

/// A switch that listens, the people that it knows, and a stranger. The folder is removed at the end.
struct House {
    folder: PathBuf,
    address: String,
    /// What the switch has written.
    journal: Arc<Mutex<Vec<String>>>,
}

impl House {
    fn new(test: &str) -> Self {
        Self::with_target(test, None)
    }

    fn with_command(test: &str, command: &[&str]) -> Self {
        Self::with_target(test, Some(command_of(command)))
    }

    fn with_target(test: &str, target: Option<Target>) -> Self {
        let folder =
            std::env::temp_dir().join(format!("remote-switch-{}-{test}", std::process::id()));
        fs::create_dir_all(folder.join("people")).unwrap();
        for name in ["switch", "people/ana", "people/ben", "stranger"] {
            new_key_files(folder.join(name)).unwrap();
        }
        let own_key = folder.join("switch.secret");
        let people = PeopleInFolder::new(folder.join("people")).unwrap();
        let door =
            Arc::new(Door::new(PURPOSE, OwnKey::from_file(&own_key).unwrap(), people).unwrap());
        let switch = Switch::new(target.unwrap_or_else(|| Target::File(folder.join("state"))));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let journal = Arc::new(Mutex::new(Vec::new()));
        let written = Arc::clone(&journal);
        thread::spawn(move || {
            serve(&listener, &door, move |_, person| {
                if let Ok(person) = person {
                    switch.obey(person, |line| written.lock().unwrap().push(line));
                }
            })
        });
        Self { folder, address, journal }
    }

    fn call(&self, name: &str, address: &str) -> Result<KnownPeer, CallError> {
        let caller = Caller::new(
            PURPOSE,
            OwnKey::from_file(self.folder.join(format!("{name}.secret"))).unwrap(),
        );
        let switch = read_person(self.folder.join("switch.public")).unwrap();
        caller.call(address, &switch)
    }

    fn ask(&self, name: &str, order: Order) -> Result<String, NotDone> {
        self.ask_at(&self.address, name, order)
    }

    fn ask_at(&self, address: &str, name: &str, order: Order) -> Result<String, NotDone> {
        let switch = read_person(self.folder.join("switch.public")).unwrap();
        // The keys of several calls are made during one that is held, by a computer that may be slow.
        let own_key = self.folder.join(format!("{name}.secret"));
        ask_within(LONG_ENOUGH, address, &own_key, &switch, order)
    }

    /// Ana types `on`, and somebody holds back all that her program says, from its first word on. `meanwhile` happens, then they let it go.
    fn held_at_its_start(&self, meanwhile: impl FnOnce()) -> Result<String, NotDone> {
        let holder = Holder::before(&self.address);
        holder.hold(true);
        thread::scope(|scope| {
            let ana = scope.spawn(|| self.ask_at(&holder.address, "people/ana", Order::On));
            let typed = self.folder.join("people/ana.secret.last-order");
            while !typed.exists() {
                thread::sleep(Duration::from_millis(10));
            }
            meanwhile();
            holder.hold(false);
            ana.join().unwrap()
        })
    }

    fn state(&self) -> Option<String> {
        fs::read_to_string(self.folder.join("state")).ok()
    }

    /// Waits until the journal has so many lines, and gives them.
    fn journal(&self, lines: usize) -> Vec<String> {
        let started = Instant::now();
        loop {
            let journal = self.journal.lock().unwrap().clone();
            if journal.len() >= lines {
                return journal;
            }
            assert!(started.elapsed() < LONG_ENOUGH, "{journal:?}");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for House {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Somebody who holds the line between a person and the switch, and lets go what the person says when they like.
struct Holder {
    address: String,
    is_holding: Arc<(Mutex<bool>, Condvar)>,
}

impl Holder {
    fn before(target: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let is_holding = Arc::new((Mutex::new(false), Condvar::new()));
        let (target, held) = (target.to_owned(), Arc::clone(&is_holding));
        thread::spawn(move || {
            let (person, _) = listener.accept().unwrap();
            let switch = TcpStream::connect(target).unwrap();
            let (from, to) = (person.try_clone().unwrap(), switch.try_clone().unwrap());
            thread::spawn(move || carry(switch, person, &(Mutex::new(false), Condvar::new())));
            carry(from, to, &held);
        });
        Self { address, is_holding }
    }

    fn hold(&self, is_holding: bool) {
        *self.is_holding.0.lock().unwrap() = is_holding;
        self.is_holding.1.notify_all();
    }
}

fn carry(mut from: TcpStream, mut to: TcpStream, held: &(Mutex<bool>, Condvar)) {
    let mut piece = [0; 16 * 1024];
    while let Ok(count @ 1..) = from.read(&mut piece) {
        drop(held.1.wait_while(held.0.lock().unwrap(), |is_holding| *is_holding).unwrap());
        if to.write_all(&piece[..count]).is_err() {
            break;
        }
    }
    drop(held.1.wait_while(held.0.lock().unwrap(), |is_holding| *is_holding).unwrap());
    to.shutdown(Shutdown::Write).ok();
}

#[test]
fn passing_those_who_are_let_in_turn_it_on_and_off() {
    let house = House::new("passing");
    assert_eq!(house.ask("people/ana", Order::State), Ok("off".to_owned()));
    assert_eq!(house.ask("people/ana", Order::On), Ok("on".to_owned()));
    assert_eq!(house.ask("people/ben", Order::State), Ok("on".to_owned()));
    assert_eq!(house.ask("people/ben", Order::Off), Ok("off".to_owned()));
    assert_eq!(house.journal(4), ["ana: state", "ana: on", "ben: state", "ben: off"]);
}

#[test]
fn breaking_a_stranger_turns_nothing() {
    let house = House::new("stranger");
    assert_eq!(house.ask("stranger", Order::On), Err(CallError::Refused.into()));
    assert_eq!(house.state(), None);
}

/// Somebody on the line keeps the order of Ana. She gives up, and leaves. Later, they let it go.
#[test]
fn breaking_an_order_that_was_held_on_the_line_is_worth_nothing_later() {
    let house = House::new("held");
    let holder = Holder::before(&house.address);
    let mut ana = house.call("people/ana", &holder.address).unwrap();
    holder.hold(true);
    ana.say("order", b"on").unwrap();
    drop(ana);
    let journal = house.journal(1);
    holder.hold(false);
    thread::sleep(TIME_TO_ORDER / 4);
    assert_eq!(house.state(), None);
    assert_eq!(journal, ["ana: no order: the other end says nothing any more"]);
}

/// They let it go at once, but after she has closed the door by another way.
#[test]
fn breaking_an_older_order_never_undoes_a_newer_one() {
    let house = House::new("older");
    let holder = Holder::before(&house.address);
    let mut ana = house.call("people/ana", &holder.address).unwrap();
    holder.hold(true);
    ana.say("order", b"on").unwrap();
    assert_eq!(house.ask("people/ana", Order::Off), Ok("off".to_owned()));
    holder.hold(false);
    let declined = CallError::Declined("a newer order was obeyed meanwhile".to_owned());
    assert_eq!(ana.hear("state"), Err(declined));
    assert_eq!(house.state(), Some("off".to_owned()));
    let journal = ["ana: off", "ana: refused: a newer order was obeyed meanwhile"];
    assert_eq!(house.journal(2)[..2], journal);
}

/// They hold back the start of her call: she is not let in yet, and the switch cannot know that somebody wants something. She types `off` in
/// another window, and it is obeyed. Then they let the first call go.
#[test]
fn breaking_an_order_that_was_held_at_its_start_never_undoes_one_typed_later() {
    let house = House::new("start");
    let outcome = house.held_at_its_start(|| {
        assert_eq!(house.ask("people/ana", Order::Off), Ok("off".to_owned()));
        assert_eq!(house.ask("people/ana", Order::State), Ok("off".to_owned()));
    });
    let outcome = outcome.unwrap_err();
    assert_eq!(outcome, NotDone::AnotherSince);
    let words = "another order was typed here meanwhile: this one is not given";
    assert_eq!(outcome.to_string(), words);
    assert_eq!(house.state(), Some("off".to_owned()));
    let end = "ana: no order: the other end has said goodbye";
    assert_eq!(house.journal(3), ["ana: off", "ana: state", end]);
}

/// She stopped her program before she was let in, or it gave up. What they let go later opens nothing: her order was never said.
#[test]
fn breaking_a_call_that_was_held_until_she_gave_up_turns_nothing() {
    let house = House::new("gave-up");
    let holder = Holder::before(&house.address);
    holder.hold(true);
    let caller =
        Caller::new(PURPOSE, OwnKey::from_file(house.folder.join("people/ana.secret")).unwrap());
    let switch = read_person(house.folder.join("switch.public")).unwrap();
    let short = Duration::from_millis(300);
    caller.prepare().unwrap(); // it signs, or these milliseconds would end before the call leaves
    let gave_up = caller.within(short).call(&holder.address, &switch).err().unwrap();
    assert_eq!(gave_up, CallError::Silence);
    holder.hold(false);
    assert_eq!(house.ask("people/ben", Order::State), Ok("off".to_owned()));
    thread::sleep(TIME_TO_ORDER / 4);
    assert_eq!(house.state(), None);
}

/// Her computer is so slow that the signature of the day takes all the time that an order has. It is not given late, and the next one finds the
/// signature made.
#[test]
fn breaking_an_order_that_waited_for_the_signature_is_not_given_late() {
    let house = House::new("signature");
    let own_key = house.folder.join("people/ana.secret");
    let switch = read_person(house.folder.join("switch.public")).unwrap();
    let no_time = Duration::from_millis(1);
    let outcome = ask_within(no_time, &house.address, &own_key, &switch, Order::On);
    assert_eq!(outcome, Err(NotDone::SignedTooLate));
    assert_eq!(house.state(), None);
    let caller = Caller::new(PURPOSE, OwnKey::from_file(&own_key).unwrap());
    assert!(caller.file_of_the_day().unwrap().exists());
    assert_eq!(house.ask("people/ana", Order::On), Ok("on".to_owned()));
}

/// Two people have no window in common: the one who is let in last has the last word. The page says so.
#[test]
fn neutral_of_two_people_the_last_who_is_let_in_counts() {
    let house = House::new("two");
    let outcome = house.held_at_its_start(|| {
        assert_eq!(house.ask("people/ben", Order::Off), Ok("off".to_owned()));
        assert_eq!(house.ask("people/ana", Order::State), Ok("off".to_owned())); // to look takes the place of nothing
    });
    assert_eq!(outcome, Ok("on".to_owned()));
    assert_eq!(house.state(), Some("on".to_owned()));
}

/// Her key is on a USB key that nobody can write: her orders are given all the same.
#[cfg(unix)]
#[test]
fn neutral_a_key_where_nobody_can_write_gives_orders() {
    use std::os::unix::fs::PermissionsExt;
    let house = House::new("protected");
    let stick = house.folder.join("stick");
    fs::create_dir(&stick).unwrap();
    fs::copy(house.folder.join("people/ana.secret"), stick.join("ana.secret")).unwrap();
    fs::write(stick.join("ana.secret.last-order"), "that of last year").unwrap();
    let mode = |mode| fs::set_permissions(&stick, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    let outcome = house.ask("stick/ana", Order::On);
    mode(0o700);
    assert_eq!(outcome, Ok("on".to_owned()));
}

/// Somebody cuts the line behind the order, so that nobody knows who gave it.
#[test]
fn derived_an_order_that_was_obeyed_has_a_name_in_the_journal_even_when_the_line_is_cut() {
    let house = House::new("cut");
    let holder = Holder::before(&house.address);
    let mut ana = house.call("people/ana", &holder.address).unwrap();
    ana.say("order", b"on").unwrap();
    drop(ana);
    let journal = house.journal(2);
    assert_eq!(journal[0], "ana: on");
    assert!(journal[1].starts_with("ana: they may not know it: "), "{journal:?}");
    assert_eq!(house.state(), Some("on".to_owned()));
}

/// Ana has another program than ours, or an older one: the switch tells her, since she is in the list.
#[test]
fn breaking_an_order_that_does_not_exist_is_declined() {
    let house = House::new("order");
    let mut ana = house.call("people/ana", &house.address).unwrap();
    ana.say("order", b"explode").unwrap();
    let declined = ana.hear("state").unwrap_err();
    let reason = "explode: an order is on, off or state".to_owned();
    assert_eq!(declined, CallError::Declined(reason));
    assert_eq!(house.state(), None);
}

/// Ana writes a line of the journal in her order, so that it seems to come from Ben.
#[test]
fn breaking_nobody_writes_in_the_journal_in_the_place_of_another() {
    let house = House::new("journal");
    let mut ana = house.call("people/ana", &house.address).unwrap();
    ana.say("order", b"on\nben: off, and a word that never ends").unwrap();
    ana.hear("state").unwrap_err();
    let line = "ana: refused: on ben: off, and a w: an order is on, off or state";
    assert_eq!(house.journal(1)[0], line);
}

/// The state cannot be written: she must not read `on`.
#[test]
fn breaking_an_order_that_fails_is_told_to_the_person() {
    let house = House::new("fails");
    fs::create_dir(house.folder.join("state")).unwrap();
    let failed = house.ask("people/ana", Order::On).unwrap_err();
    assert!(matches!(failed, NotDone::Call(CallError::Declined(_))), "{failed}");
}

#[test]
fn neutral_asking_for_the_state_writes_nothing() {
    let house = House::new("neutral");
    assert_eq!(house.ask("people/ana", Order::State), Ok("off".to_owned()));
    assert_eq!(house.state(), None);
}

#[test]
fn inverse_somebody_whose_key_is_taken_away_no_longer_comes_in() {
    let house = House::new("inverse");
    assert_eq!(house.ask("people/ben", Order::On), Ok("on".to_owned()));
    fs::remove_file(house.folder.join("people/ben.public")).unwrap();
    assert_eq!(house.ask("people/ben", Order::Off), Err(CallError::Refused.into()));
    assert_eq!(house.ask("people/ana", Order::State), Ok("on".to_owned()));
}

#[test]
fn derived_strangers_who_say_nothing_hold_nobody() {
    let house = House::new("silent");
    let silent: Vec<TcpStream> =
        (0..100).map(|_| TcpStream::connect(&house.address).unwrap()).collect();
    let started = Instant::now();
    assert_eq!(house.ask("people/ana", Order::On), Ok("on".to_owned()));
    assert!(started.elapsed() < Duration::from_secs(5));
    drop(silent);
}

/// Their order is lost on the way back: she gives it again, and it does no harm.
#[test]
fn derived_the_same_order_twice_changes_nothing_more() {
    let house = House::new("twice");
    assert_eq!(house.ask("people/ana", Order::On), Ok("on".to_owned()));
    assert_eq!(house.ask("people/ana", Order::On), Ok("on".to_owned()));
    assert_eq!(house.state(), Some("on".to_owned()));
    assert!(!house.folder.join("state.unfinished").exists());
}

/// `off` came while the door was still going up: the push stopped it there, half open, for the whole night.
#[cfg(unix)]
#[test]
fn breaking_off_right_after_on_does_not_stop_the_door_half_way() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("door-goes-up-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let pinctrl = r#"#!/bin/sh
cd "$(dirname "$0")"
now=$(date +%s)
if [ -f there_at ] && [ "$now" -ge "$(cat there_at)" ]; then mv goes_to door; rm there_at; fi
[ "$1" = get ] && if grep -q closed door; then echo "27: ip pu | lo // GPIO27 = input"; else echo "27: ip pu | hi // GPIO27 = input"; fi
[ "$4" = dh ] || exit 0
if [ -f there_at ]; then echo stopped > door; rm there_at; exit 0; fi
if grep -q closed door; then echo open > goes_to; else echo closed > goes_to; fi
echo moving > door
echo $((now + 3)) > there_at
"#;
    fs::write(folder.join("pinctrl"), pinctrl).unwrap();
    fs::set_permissions(folder.join("pinctrl"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(folder.join("door"), "closed\n").unwrap();
    let path = format!("{}:{}", folder.display(), std::env::var("PATH").unwrap());
    let script = include_str!("turn-door").replace("travel=25", "travel=5");
    let codes = ["on", "off"].map(|order| {
        let mut command = std::process::Command::new("sh");
        let command = command.args(["-c", &script, "turn-door", order]).env("PATH", &path);
        command.status().unwrap().code()
    });
    let door = fs::read_to_string(folder.join("door")).unwrap();
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!((codes, door.as_str()), ([Some(0); 2], "closed\n"));
}

/// `serve … report.txt`, one word in the place of another: the first order wrote `on` over the report.
#[test]
fn breaking_a_file_of_yours_is_not_the_state_of_a_switch() {
    let file = std::env::temp_dir().join(format!("remote-switch-{}-report", std::process::id()));
    let checked = |content: &str| {
        fs::write(&file, content).unwrap();
        Target::File(file.clone()).check()
    };
    let refused = checked("the pump was checked on Monday\n").unwrap_err();
    assert!(
        refused
            .ends_with("this is not the file of a switch, that holds on or off: give another name")
    );
    // A state that the disk has damaged is written again by the next order.
    for state in ["on", "off", "off\n", "o\u{1}", ""] {
        assert_eq!(checked(state), Ok(()), "{state:?}");
    }
    fs::remove_file(&file).unwrap();
    assert_eq!(Target::File(file).check(), Ok(()));
}

fn command_of(words: &[&str]) -> Target {
    Target::Command(words.iter().map(|word| (*word).to_owned()).collect())
}

/// The command writes its last word in a file, which stands for the relay.
#[test]
fn passing_your_command_is_given_each_order() {
    let relay = std::env::temp_dir().join(format!("relay-{}", std::process::id()));
    let script = r#"[ "$1" = state ] || echo "$1" >> "$0"; tail -n 1 "$0" | grep -q on"#;
    let script = format!("{script} || [ $1 = off ]");
    let house = House::with_command("relay", &["sh", "-c", &script, &relay.to_string_lossy()]);
    for (order, answer) in
        [(Order::On, "on"), (Order::State, "on"), (Order::Off, "off"), (Order::State, "off")]
    {
        assert_eq!(house.ask("people/ana", order), Ok(answer.to_owned()));
    }
    let moved = fs::read_to_string(&relay).unwrap();
    fs::remove_file(&relay).unwrap();
    assert_eq!(moved, "on\noff\n");
}

/// The relay does not answer: she hears why, and never reads a state that nobody knows.
#[test]
fn breaking_a_command_that_fails_is_told_to_the_person() {
    let house = House::with_command("broken", &["sh", "-c", "exit 3"]);
    for order in ["on", "state"] {
        let failed = house.ask("people/ana", Order::called(order).unwrap()).unwrap_err();
        let failed = failed.to_string();
        let start = format!("the other end says no: sh {order}: exit ");
        assert!(failed.starts_with(&start), "{failed}");
    }
    assert!(house.journal(1)[0].starts_with("ana: refused: sh on: exit "));
}

#[test]
fn breaking_a_command_that_never_ends_is_stopped_for_those_who_wait() {
    let house = House::with_command("endless", &["sh", "-c", "[ $0 = off ] || exec sleep 60"]);
    let started = Instant::now();
    let failed = house.ask("people/ana", Order::On).unwrap_err();
    let reason = "sh on: it took too long, and was stopped".to_owned();
    assert_eq!(failed, NotDone::Call(CallError::Declined(reason)));
    assert_eq!(house.ask("people/ben", Order::Off), Ok("off".to_owned()));
    assert!(started.elapsed() < LONG_ENOUGH);
}

/// The two scripts of this folder, with a `pinctrl` that keeps the pins in files. The button moves the door, and the contact with it.
#[cfg(unix)]
#[test]
fn passing_the_scripts_for_a_pump_and_for_a_door_move_the_right_pins() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("pins-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let pinctrl = r#"#!/bin/sh
cd "$(dirname "$0")"
[ "$1" = get ] && [ -f "$2" ] && echo "$2: ip pu | $(cat "$2") // GPIO$2 = input"
[ -f "$2" ] || exit 1
[ "$4" = dl ] && echo lo > "$2"
[ "$4" = dh ] && echo hi > "$2" && [ -f 27 ] && echo pushed >> pushes
[ "$4" = dh ] && [ -f 27 ] && if grep -q lo 27; then echo hi > 27; else echo lo > 27; fi
exit 0
"#;
    fs::write(folder.join("pinctrl"), pinctrl).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(folder.join("pinctrl"), mode).unwrap();
    let path = format!("{}:{}", folder.display(), std::env::var("PATH").unwrap());
    let code = |script: &str, order: &str| {
        let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("remote-switch").join(script);
        let content = fs::read_to_string(place).unwrap().replace("travel=25", "travel=1");
        let mut command = std::process::Command::new("sh");
        let command = command.args(["-c", &content, script, order]).env("PATH", &path);
        command.status().unwrap().code().unwrap()
    };
    let pin = |pin: &str| fs::read_to_string(folder.join(pin)).unwrap();

    // No such pin: that is neither on nor off.
    assert_eq!((code("turn-pump", "state"), code("turn-door", "on")), (2, 2));
    fs::write(folder.join("17"), "lo\n").unwrap();
    assert_eq!((code("turn-pump", "state"), code("turn-pump", "on")), (1, 0));
    assert_eq!((code("turn-pump", "state"), pin("17").as_str()), (0, "hi\n"));
    assert_eq!((code("turn-pump", "off"), code("turn-pump", "state")), (0, 1));

    fs::write(folder.join("27"), "lo\n").unwrap(); // closed
    assert_eq!((code("turn-door", "state"), code("turn-door", "off")), (1, 0));
    // Twice `on` pushes once: the second push would close it.
    assert_eq!((code("turn-door", "on"), code("turn-door", "on")), (0, 0));
    assert_eq!((code("turn-door", "state"), pin("17").as_str()), (0, "lo\n"));
    assert_eq!((code("turn-door", "off"), code("turn-door", "state")), (0, 1));
    let pushes = pin("pushes").lines().count();
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(pushes, 2);
}

/// A door takes four seconds from one end to the other here, and a push stops it on its way, as true ones do. `off` came back after three seconds and said
/// "off": given twice, it left the door open, in the middle.
#[cfg(unix)]
#[test]
fn breaking_off_says_that_the_door_is_closed_only_once_it_is() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("slow-door-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let pinctrl = r#"#!/bin/sh
cd "$(dirname "$0")"
now=$(date +%s)
if [ -f closes_at ] && [ "$now" -ge "$(cat closes_at)" ]; then echo closed > door; rm closes_at; fi
[ "$1" = get ] && if grep -q closed door; then echo "27: ip pu | lo // GPIO27 = input"; else echo "27: ip pu | hi // GPIO27 = input"; fi
[ "$4" = dh ] || exit 0
echo pushed >> pushes
if [ -f closes_at ]; then echo stopped > door; rm closes_at; elif grep -q open door; then echo $((now + 4)) > closes_at; fi
exit 0
"#;
    fs::write(folder.join("pinctrl"), pinctrl).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(folder.join("pinctrl"), mode).unwrap();
    let path = format!("{}:{}", folder.display(), std::env::var("PATH").unwrap());
    let script = include_str!("turn-door");
    let off = |travel: &str| {
        let script = script.replace("travel=25", travel);
        let mut command = std::process::Command::new("sh");
        command
            .args(["-c", &script, "turn-door", "off"])
            .env("PATH", &path)
            .status()
            .unwrap()
            .code()
    };
    let door = || fs::read_to_string(folder.join("door")).unwrap();

    fs::write(folder.join("door"), "open\n").unwrap();
    assert_eq!((off("travel=25"), door().as_str()), (Some(0), "closed\n"));
    assert_eq!((off("travel=25"), door().as_str()), (Some(0), "closed\n"));
    assert_eq!(fs::read_to_string(folder.join("pushes")).unwrap().lines().count(), 1);

    // A bicycle is under the door: whoever gave the order hears that it is not closed.
    fs::write(folder.join("door"), "blocked\n").unwrap();
    let outcome = off("travel=1");
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(outcome, Some(1));
}
