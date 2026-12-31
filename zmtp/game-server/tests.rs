use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use super::*;
use demo::Walker;
use intruder::{Intruder, Moment, Reports, Stage, at_each_moment};
use link::{Line, Link};

const PATIENCE: Duration = Duration::from_secs(20);

struct Server {
    stage: Stage,
    address: String,
    reports: Reports,
}

fn start(players: &[&str]) -> Server {
    let stage = Stage::with_keys_of(players).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (report, reports) = Reports::new();
    let keys = stage.keys();
    thread::spawn(move || game::serve(&quick(report), &listener, &keys));
    Server { stage, address, reports }
}

fn quick(report: link::Report) -> Line {
    Line { longest_silence: Duration::from_secs(1), ..game::line(report) }
}

fn quiet() -> Line {
    quick(Arc::new(|_| {}))
}

impl Server {
    fn join(&self, name: &str) -> Link {
        quiet().call(&self.address, &self.stage.key_of(name)).unwrap()
    }

    /// The worlds that a player sees, one for each change, and what sends their moves.
    fn play(&self, name: &str) -> (Receiver<String>, Speaker) {
        let ((worlds, seen), (hand, speaker)) = (channel(), channel());
        let (address, key) = (self.address.clone(), self.stage.key_of(name));
        thread::spawn(move || {
            let start = |speaker| hand.send(speaker).unwrap();
            let see = |world: &str| worlds.send(world.to_owned()).unwrap_or_default();
            player::play(&quiet(), &address, &key, start, see).map_err(|_| ())
        });
        (seen, speaker.recv_timeout(PATIENCE).unwrap())
    }
}

/// Worlds go by until this one.
fn wait_for(player: &mut Link, expected: &str) {
    let started = Instant::now();
    loop {
        let world = player.hear().unwrap().unwrap().concat();
        if world == expected.as_bytes() {
            return;
        }
        assert!(started.elapsed() < PATIENCE, "{}", String::from_utf8_lossy(&world));
    }
}

#[test]
fn passing_every_player_sees_the_others_move() {
    let server = start(&["ada", "bob"]);
    let (mut ada, mut bob) = (server.join("ada"), server.join("bob"));
    wait_for(&mut ada, "ada 0 0, bob 0 0");
    bob.say(&[b"north"]).unwrap();
    wait_for(&mut ada, "ada 0 0, bob 0 1");
    ada.say(&[b"west"]).unwrap();
    wait_for(&mut bob, "ada -1 0, bob 0 1");
}

/// The whole demonstration, that the page shows.
#[test]
fn breaking_somebody_on_the_cable_reads_nothing_and_changes_nothing() {
    let changed = "a message was changed on the way, or is not from the other end";
    assert_eq!(
        demo::play().unwrap(),
        [
            "bob sees: ada 0 0, bob 0 0",
            "somebody holds the cable of ada, and looks for \"bob\": nothing",
            &format!("they change a message: the line ends, {changed}"),
            "they send one twice: the line ends, a message came twice",
            "they take one away: the line ends, a message was taken on the way",
            &format!("they send one of their own: the line ends, {changed}"),
            "they call with a key of their own: not let in, this is not the key of ada",
            "ada called again each time, and made her four steps. bob sees: ada 4 0, bob 0 0",
        ]
    );
}

/// Somebody strikes at each moment: ada comes to her place, and never a step further.
#[test]
fn breaking_no_moment_is_good_to_push_a_player() {
    let story = |moment: Moment| {
        let server = start(&["ada", "bob"]);
        let mut bob = server.join("bob");
        let intruder = Intruder::who_waits_for(server.address.parse().unwrap(), moment).unwrap();
        let mut ada = Walker::new(&quiet(), &intruder.address, server.stage.key_of("ada"));
        ada.walk_to(3).unwrap();
        wait_for(&mut bob, "ada 3 0, bob 0 0");
        for _ in 0..5 {
            assert_eq!(bob.hear().unwrap().unwrap().concat(), b"ada 3 0, bob 0 0", "{moment:?}");
        }
    };
    at_each_moment(16, story);
}

#[test]
fn breaking_who_says_where_they_are_is_out() {
    let server = start(&["ada", "eve"]);
    let mut ada = server.join("ada");
    let mut eve = server.join("eve");
    wait_for(&mut ada, "ada 0 0, eve 0 0");
    eve.say(&[b"at 1000 1000"]).unwrap();
    assert_eq!(server.reports.next_with("eve").unwrap(), "eve is gone: an unknown direction");
    let reason = loop {
        match eve.hear() {
            Ok(world) => assert!(world.is_some()),
            Err(error) => break error.to_string(),
        }
    };
    assert_eq!(reason, "the other end says no: an unknown direction");
}

/// A thousand moves in a row win one step at each tick, and no more.
#[test]
fn breaking_who_sends_more_goes_no_faster() {
    let server = start(&["ada"]);
    let mut ada = server.join("ada");
    wait_for(&mut ada, "ada 0 0");
    let started = Instant::now();
    for _ in 0..1_000 {
        ada.say(&[b"east"]).unwrap();
    }
    ada.say(&[b"north"]).unwrap();
    let place = loop {
        let world = String::from_utf8(ada.hear().unwrap().unwrap().concat()).unwrap();
        if let Some(east) = world.strip_suffix(" 1").and_then(|world| world.strip_prefix("ada ")) {
            break east.parse::<u128>().unwrap();
        }
    };
    // The server goes on reading the moves once they are all said.
    let ticks = started.elapsed().as_millis() / 33;
    assert!(place <= ticks + 3, "{place} steps in {ticks} ticks");
}

#[test]
fn neutral_a_player_who_reads_nothing_holds_nobody() {
    let server = start(&["ada", "asleep"]);
    let _asleep = server.join("asleep");
    let mut ada = server.join("ada");
    for step in 1..=20 {
        ada.say(&[b"east"]).unwrap();
        wait_for(&mut ada, &format!("ada {step} 0, asleep 0 0"));
    }
}

/// The line was cut, and the server does not know it yet.
#[test]
fn inverse_a_player_who_comes_back_is_where_they_were() {
    let server = start(&["ada"]);
    let mut before = server.join("ada");
    before.say(&[b"east"]).unwrap();
    wait_for(&mut before, "ada 1 0");
    let mut after = server.join("ada");
    after.say(&[b"east"]).unwrap();
    wait_for(&mut after, "ada 2 0");
    while before.hear().is_ok() {}
    after.say(&[b"east"]).unwrap();
    wait_for(&mut after, "ada 3 0"); // the end of the old line did not take her out
}

/// Ada is in a tunnel: she stays in the world for a while, and it is there that she finds herself. Bob said goodbye, and is out at once.
#[test]
fn inverse_a_line_that_was_cut_is_no_goodbye() {
    let server = start(&["ada", "bob", "eve"]);
    let (mut ada, mut bob, mut eve) = (server.join("ada"), server.join("bob"), server.join("eve"));
    for player in [&ada, &bob] {
        player.say(&[b"north"]).unwrap();
    }
    wait_for(&mut eve, "ada 0 1, bob 0 1, eve 0 0");
    ada.speaker().cut();
    bob.hang_up().unwrap();
    server.reports.next_with("ada is gone").unwrap();
    wait_for(&mut eve, "ada 0 1, eve 0 0");
    ada = server.join("ada");
    ada.say(&[b"north"]).unwrap();
    wait_for(&mut eve, "ada 0 2, eve 0 0");
    bob = server.join("bob");
    wait_for(&mut bob, "ada 0 2, bob 0 1, eve 0 0");
}

#[test]
fn derived_a_player_sees_a_world_once_until_somebody_moves() {
    let server = start(&["ada"]);
    let (seen, ada) = server.play("ada");
    let start = seen.iter().find(|world| !world.is_empty()).unwrap();
    assert_eq!(start, "ada 0 0");
    assert!(seen.recv_timeout(Duration::from_millis(200)).is_err());
    ada.say(&[b"south"]).unwrap();
    assert_eq!(seen.recv_timeout(PATIENCE).unwrap(), "ada 0 -1");
}

/// Everybody is here, with the longest names, at the end of the world: all of them see it.
#[test]
fn derived_the_largest_world_fits_in_a_message() {
    let player = format!("{} {} {}", "n".repeat(64), i32::MIN, i32::MIN);
    let world = vec![player; game::MOST_PLAYERS].join(", ");
    assert!(quiet().check(&[world.as_bytes()]).is_ok());
}
