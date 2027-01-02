//! The server that every sensor calls, in `listener.rs`, with strangers among them.

use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;
use listener::{LOG, MOST_LINES_OPEN, TIME_FOR_A_TRUE_LINE};

const PATIENCE: Duration = Duration::from_secs(20);
/// What the note is called while it is written.
const UNFINISHED_NOTE: &str = "last-numbers.being-written";

/// A server that is never stopped, as the tests end before it, and all that it told.
struct Served {
    address: SocketAddr,
    told: Arc<Mutex<Vec<String>>>,
}

impl Served {
    fn open(fleet: &Fleet, folder: &str) -> Self {
        let readings = Readings::open(&fleet.at(folder)).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (keys, told) = (fleet.keys(), Arc::new(Mutex::new(Vec::new())));
        let tells = Arc::clone(&told);
        thread::spawn(move || {
            listen(&listener, keys, readings, move |_, line| {
                tells.lock().unwrap().push(match line {
                    Line::Good(reading) => format!("{} {}", reading.sensor, reading.number),
                    Line::Refused(why) => why.to_owned(),
                });
            })
        });
        Self { address, told }
    }

    fn call(&self) -> TcpStream {
        let line = TcpStream::connect(self.address).unwrap();
        line.set_read_timeout(Some(PATIENCE)).unwrap();
        line
    }

    /// `1 1` is a reading, and `11 1` is another one. Anything else is a part of what was said of a refusal.
    fn says(&self, words: &str) -> bool {
        let is_a_reading = words.starts_with(|first: char| first.is_ascii_digit());
        let is_it = |told: &String| if is_a_reading { told == words } else { told.contains(words) };
        self.told.lock().unwrap().iter().any(is_it)
    }

    /// Until the server has told this, or for far too long.
    fn waits_for(&self, words: &str) {
        let start = Instant::now();
        while !self.says(words) {
            assert!(start.elapsed() < PATIENCE, "{words}: {:?}", self.told.lock().unwrap());
            thread::sleep(Duration::from_millis(5));
        }
    }
}

/// What the disk of a server has when somebody pulls its plug: another one starts from it.
fn disk_of(fleet: &Fleet, from: &str, to: &str) {
    fs::create_dir(fleet.at(to)).unwrap();
    for name in [LOG, "last-numbers"] {
        fs::copy(fleet.at(from).join(name), fleet.at(to).join(name)).unwrap();
    }
}

fn log(fleet: &Fleet, folder: &str) -> String {
    fs::read_to_string(fleet.at(folder).join(LOG)).unwrap()
}

/// The first one alone was heard, for as long as it kept its line.
#[test]
fn passing_forty_sensors_that_keep_their_line_are_all_heard() {
    const FORTY: u32 = 40;
    let fleet = Fleet::new("forty");
    list_public_keys(&fleet.0, FORTY).unwrap();
    let served = Served::open(&fleet, "river");
    // Signed before anybody calls: on a machine that is busy, the last one would have said nothing for so long that it is let go.
    let mut sensors: Vec<Sensor> = (1..=FORTY).map(|sensor| fleet.sensor(sensor)).collect();
    let mut sign = |()| -> Vec<String> {
        sensors.iter_mut().map(|sensor| line_of(sensor, b"2.10 m") + "\n").collect()
    };
    let rounds = [(); 3].map(&mut sign);
    let mut lines: Vec<TcpStream> = (0..FORTY).map(|_| served.call()).collect();
    for signed in &rounds {
        for (line, reading) in lines.iter_mut().zip(signed) {
            line.write_all(reading.as_bytes()).unwrap();
        }
    }
    for sensor in 1..=FORTY {
        for number in 1..=3 {
            served.waits_for(&format!("{sensor} {number}"));
        }
    }
    // The log is a file of signed readings like another: whoever has the list checks it again.
    let kept: Vec<String> = log(&fleet, "river").lines().map(str::to_owned).collect();
    let verdict = fleet.check(&kept);
    assert_eq!((verdict.line_count, verdict.refused, verdict.missing), (120, vec![], vec![]));
}

#[test]
fn breaking_whoever_says_nothing_true_is_let_go_and_keeps_nobody_waiting() {
    let fleet = Fleet::new("silence");
    let served = Served::open(&fleet, "river");
    let mut said = fleet.lines(1).remove(0);
    said.push('\n');
    let mut silent = served.call();
    let mut slow = served.call();
    let start = Instant::now();
    served.call().write_all(said.as_bytes()).unwrap();
    served.waits_for("1 1");
    assert!(start.elapsed() < TIME_FOR_A_TRUE_LINE * 3 / 4, "the sensor waited for a stranger");
    // One letter from time to time is not a reading.
    while slow.write_all(b"1").is_ok() {
        assert!(start.elapsed() < PATIENCE, "a letter from time to time keeps its place");
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(silent.read(&mut [0; 1]).unwrap(), 0, "the silent one is let go");
    served.waits_for("its line ends: no true reading came in time");
}

#[test]
fn breaking_strangers_who_take_every_place_keep_no_sensor_out() {
    let fleet = Fleet::new("places");
    let served = Served::open(&fleet, "river");
    let [mut first, mut second] = [fleet.sensor(1), fleet.sensor(2)];
    let old = line_of(&mut first, b"2.10 m") + "\n";
    let mut its_line = served.call();
    its_line.write_all(old.as_bytes()).unwrap();
    served.waits_for("1 1");
    // They kept a line of the sensor, and say it: it came already, and gives them no better place.
    let strangers: Vec<TcpStream> = (0..70)
        .map(|_| {
            let mut stranger = served.call();
            stranger.write_all(old.as_bytes()).ok();
            stranger
        })
        .collect();
    let mut another = served.call();
    another.write_all((line_of(&mut second, b"2.11 m") + "\n").as_bytes()).unwrap();
    served.waits_for("2 1");
    its_line.write_all((line_of(&mut first, b"2.12 m") + "\n").as_bytes()).unwrap();
    served.waits_for("1 2");
    drop(strangers);
    assert_eq!(log(&fleet, "river").lines().count(), 3);
}

#[test]
fn breaking_strangers_who_gave_their_place_are_heard_no_more() {
    let fleet = Fleet::new("sent-away");
    let served = Served::open(&fleet, "river");
    let strangers: Vec<TcpStream> = (0..3 * MOST_LINES_OPEN).map(|_| served.call()).collect();

    // Those who still have a place are let go for their silence. The others left before, on Windows too, where closing a connection does not wake the thread
    // that reads it.
    served.waits_for("no true reading came in time");
    thread::sleep(Duration::from_secs(1));

    let told = served.told.lock().unwrap();
    let silent = told.iter().filter(|line| line.contains("no true reading")).count();
    assert!(silent <= MOST_LINES_OPEN, "{silent} were heard to the end");
    drop(strangers);
}

/// A sensor that starts again, or a gateway that forgets it, cuts its line in the middle: the server of all the others fell.
#[test]
fn breaking_a_line_that_is_cut_stops_no_other() {
    let fleet = Fleet::new("line-cut");
    let served = Served::open(&fleet, "river");
    let lines = fleet.lines(3);
    let mut cut = served.call();
    cut.write_all(format!("{}\n{}", lines[0], &lines[1][..40]).as_bytes()).unwrap();
    cut.shutdown(Shutdown::Both).unwrap();
    served.waits_for("this is not a signed reading");
    let mut whole = served.call();
    whole.write_all(format!("{}\n{}\n", lines[1], lines[2]).as_bytes()).unwrap();
    for told in ["1 1", "2 1", "3 1"] {
        served.waits_for(told);
    }
}

/// The numbers were in the memory alone: after a stop, a reading of a calm day that somebody had kept came in as a new one.
#[test]
fn breaking_an_old_reading_is_known_after_a_stop() {
    let fleet = Fleet::new("old-reading");
    let served = Served::open(&fleet, "river");
    let lines = fleet.lines(5);
    served.call().write_all((lines[..3].join("\n") + "\n").as_bytes()).unwrap();
    served.waits_for("3 1");
    disk_of(&fleet, "river", "after-the-stop");
    let again = Served::open(&fleet, "after-the-stop");
    again.call().write_all((lines.join("\n") + "\n").as_bytes()).unwrap();
    for told in ["number 1 of sensor 1 came already", "number 1 of sensor 3 came already", "2 2"] {
        again.waits_for(told);
    }
    assert_eq!(log(&fleet, "after-the-stop").lines().collect::<Vec<_>>(), lines);
}

#[test]
fn inverse_the_numbers_are_found_again_in_the_log() {
    let fleet = Fleet::new("log");
    let lines = fleet.lines(9);
    let folder = fleet.at("river");
    fs::create_dir(&folder).unwrap();
    // The sensor 1 has a hole, and the power went in the middle of the last line.
    let kept = [&lines[..3], &lines[4..8]].concat().join("\n") + "\n";
    fs::write(folder.join(LOG), format!("{kept}{}", &lines[8][..50])).unwrap();
    let found = Readings::open(&folder).unwrap().last_numbers().clone();
    let mut expected = LastNumbers::new();
    fleet.check_after(&[&lines[..3], &lines[4..8]].concat(), &mut expected);
    assert_eq!(found, expected);
    assert_eq!(log(&fleet, "river"), kept);
    // The note says it now, and so it does once the log is put away.
    Readings::open(&folder).unwrap().put_away(&fleet.at("march.log")).unwrap();
    assert_eq!(fs::read_to_string(fleet.at("march.log")).unwrap(), kept);
    assert_eq!(Readings::open(&folder).unwrap().last_numbers(), &expected);
    // A note that lost a letter would let old readings in.
    let note = folder.join("last-numbers");
    let text = fs::read_to_string(&note).unwrap();
    fs::write(&note, text.replacen('3', "2", 1)).unwrap();
    assert!(Readings::open(&folder).err().unwrap().contains("this list was cut or changed"));
}

/// Twenty readings, far less than what is written between two notes: the log was carried away by hand, and the same twenty came in as new ones.
#[test]
fn breaking_a_log_put_away_lets_no_old_reading_in() {
    let fleet = Fleet::new("put-away");
    let lines = fleet.lines(20);
    let served = Served::open(&fleet, "river");
    served.call().write_all((lines.join("\n") + "\n").as_bytes()).unwrap();
    served.waits_for("2 7");
    disk_of(&fleet, "river", "stopped");
    let archive = fleet.at("march.log");
    Readings::open(&fleet.at("stopped")).unwrap().put_away(&archive).unwrap();
    assert_eq!(fs::read_to_string(&archive).unwrap().lines().collect::<Vec<_>>(), lines);

    let again = Served::open(&fleet, "stopped");
    again.call().write_all((lines.join("\n") + "\n").as_bytes()).unwrap();

    again.waits_for("number 7 of sensor 2 came already");
    assert_eq!(log(&fleet, "stopped"), "");
}

/// Carried away by hand, the log has numbers that nothing else knows. The server says so, and starts once it is back.
#[test]
fn breaking_a_log_carried_away_by_hand_stops_the_server() {
    let fleet = Fleet::new("by-hand");
    let served = Served::open(&fleet, "river");
    served.call().write_all((fleet.lines(3).join("\n") + "\n").as_bytes()).unwrap();
    served.waits_for("3 1");
    disk_of(&fleet, "river", "stopped");
    let (log, elsewhere) = (fleet.at("stopped").join(LOG), fleet.at("elsewhere.log"));
    fs::rename(&log, &elsewhere).unwrap();
    for _again in 0..2 {
        let why = Readings::open(&fleet.at("stopped")).err().unwrap();
        assert!(why.contains("old readings would be taken again"), "{why}");
    }
    fs::rename(&elsewhere, &log).unwrap();
    assert_eq!(Readings::open(&fleet.at("stopped")).unwrap().last_numbers().len(), 3);
}

/// A disk that takes the reading, and not the note that goes with it: that reading has not come, or a log carried away by hand would not be missed.
#[test]
fn breaking_a_first_reading_that_cannot_be_noted_has_not_come() {
    let fleet = Fleet::new("no-note");
    let served = Served::open(&fleet, "river");
    let in_the_way = fleet.at("river").join(UNFINISHED_NOTE);
    fs::create_dir(&in_the_way).unwrap();
    let said = fleet.lines(3).join("\n") + "\n";
    served.call().write_all(said.as_bytes()).unwrap();
    served.waits_for("its line ends");
    assert!(!served.says("1 1") && served.says("last-numbers"));

    fs::remove_dir(&in_the_way).unwrap();
    served.call().write_all(said.as_bytes()).unwrap();
    served.waits_for("3 1");
    assert_eq!(log(&fleet, "river"), said);
    disk_of(&fleet, "river", "stopped");
    fs::remove_file(fleet.at("stopped").join(LOG)).unwrap();
    let why = Readings::open(&fleet.at("stopped")).err().unwrap();
    assert!(why.contains("old readings would be taken again"), "{why}");
}

/// Linux has a disk in memory, beside the one of the tests.
#[cfg(target_os = "linux")]
#[test]
fn breaking_a_log_goes_on_no_other_disk() {
    let fleet = Fleet::new("other-disk");
    let folder = fleet.at("river");
    drop(Readings::open(&folder).unwrap());
    let elsewhere = format!("/dev/shm/signed-readings-{}.log", std::process::id());
    let why = Readings::open(&folder).unwrap().put_away(Path::new(&elsewhere)).unwrap_err();
    assert!(why.ends_with("on the disk where it is, then copy it"), "{why}");
    assert_eq!(log(&fleet, "river"), "");
}

/// The power goes between the note and the move: the log is still there, and the next time puts it away.
#[test]
fn neutral_a_log_whose_move_was_cut_is_put_away_the_next_time() {
    let fleet = Fleet::new("cut-move");
    let folder = fleet.at("river");
    fs::create_dir(&folder).unwrap();
    let kept = fleet.lines(5).join("\n") + "\n";
    fs::write(folder.join(LOG), &kept).unwrap();
    let taken = fleet.at("taken");
    fs::write(&taken, "somebody's").unwrap();
    let why = Readings::open(&folder).unwrap().put_away(&taken).unwrap_err();
    assert!(why.ends_with("is there already"), "{why}");
    let missing = fleet.at("no-such-folder").join("march.log");
    Readings::open(&folder).unwrap().put_away(&missing).unwrap_err();
    assert_eq!(log(&fleet, "river"), kept);
    let known = Readings::open(&folder).unwrap().last_numbers().clone();
    assert_eq!(known.len(), 3, "sensors");
    Readings::open(&folder).unwrap().put_away(&fleet.at("march.log")).unwrap();
    assert_eq!(Readings::open(&folder).unwrap().last_numbers(), &known);
}

#[test]
fn breaking_two_servers_do_not_share_a_folder() {
    let fleet = Fleet::new("two-servers");
    let first = Readings::open(&fleet.at("river")).unwrap();
    let why = Readings::open(&fleet.at("river")).err().unwrap();
    assert!(why.ends_with("another server has these readings"), "{why}");
    drop(first);
    Readings::open(&fleet.at("river")).unwrap();
}

/// What the disk does not take has not come: the sensor says it again, and nothing is lost.
#[cfg(unix)]
#[test]
fn breaking_a_disk_that_is_full_takes_no_number() {
    let name = "tests::listener_tests::breaking_a_disk_that_is_full_takes_no_number";
    if !little_room::has_little_room(name) {
        return;
    }
    let fleet = Fleet::new("full-disk");
    let served = Served::open(&fleet, "river");
    let lines = fleet.lines(3 * little_room::TOO_MUCH_BYTES / 300);
    let mut sensor = served.call();
    for (count, line) in (1..).zip(&lines) {
        if sensor.write_all(format!("{line}\n").as_bytes()).is_err() {
            break;
        }
        if count == 1 {
            served.waits_for("1 1"); // what comes in one piece is kept or refused in one piece
        }
    }
    served.waits_for("File too large");
    let kept = log(&fleet, "river");
    assert!(kept.ends_with('\n') && !kept.is_empty());
    let count = kept.lines().count();
    assert_eq!(kept.lines().collect::<Vec<_>>(), lines[..count]);
    // There is room again: what was kept is known, and the rest is new.
    disk_of(&fleet, "river", "with-room");
    let numbers = Readings::open(&fleet.at("with-room")).unwrap().last_numbers().clone();
    let mut expected = LastNumbers::new();
    fleet.check_after(&lines[..count], &mut expected);
    assert_eq!(numbers, expected);
}
