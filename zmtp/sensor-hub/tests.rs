use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use super::*;
use ends::MOST_KEPT_MEASURES;
use intruder::shares::own_share_of;
use intruder::{Intruder, Moment, Reports, Stage, at_each_moment, one_line_too_many};

use link::{Line, LinkError};

const PATIENCE: Duration = Duration::from_secs(20);
/// For the lines that somebody cuts.
const SHORT_SILENCE: Duration = Duration::from_secs(1);

struct House {
    stage: Stage,
    sensors: String,
    screens: String,
    reports: Reports,
}

fn quiet() -> Report {
    Arc::new(|_| {})
}

fn quick(line: Line) -> Line {
    Line { longest_silence: SHORT_SILENCE, ..line }
}

fn start(sensors: &[&str], screens: &[&str]) -> House {
    let stage = Stage::with_keys_of(sensors).unwrap();
    for name in screens {
        new_key_for(&stage.file("screens").to_string_lossy(), name).unwrap();
    }
    let (report, reports) = Reports::new();
    let doors =
        [TcpListener::bind("127.0.0.1:0").unwrap(), TcpListener::bind("127.0.0.1:0").unwrap()];
    let addresses = doors.each_ref().map(|door| door.local_addr().unwrap().to_string());
    open_doors(&stage, doors, &report);
    let [sensors, screens] = addresses;
    House { stage, sensors, screens, reports }
}

fn open_doors(stage: &Stage, [sensors, screens]: [TcpListener; 2], report: &Report) {
    let lines = [line_of_the_sensors(Arc::clone(report)), line_of_the_screens(Arc::clone(report))];
    let [sensor_line, screen_line] = lines.map(quick);
    let sensors = Door { line: sensor_line, listener: sensors, keys: stage.keys() };
    let screens = Door { line: screen_line, listener: screens, keys: stage.file("screens") };
    thread::spawn(move || hub::serve(sensors, screens).map_err(|_| ()));
}

impl House {
    fn sensor(&self, name: &str) -> Arc<Sensor> {
        self.sensor_at(name, &self.sensors)
    }

    /// It calls again as soon as the line ends.
    fn sensor_at(&self, name: &str, address: &str) -> Arc<Sensor> {
        let sensor = Arc::new(Sensor::new(&quick(line_of_the_sensors(quiet()))).unwrap());
        let (calling, address) = (Arc::downgrade(&sensor), address.to_owned());
        let key = self.stage.key_of(name);
        thread::spawn(move || {
            while let Some(calling) = calling.upgrade() {
                if calling.deliver(&address, &key).is_err() {
                    thread::sleep(Duration::from_millis(20));
                }
            }
        });
        sensor
    }

    fn screen(&self, name: &str, prefix: &'static str) -> Receiver<String> {
        self.screen_at(name, &self.screens, prefix)
    }

    fn screen_at(&self, name: &str, address: &str, prefix: &'static str) -> Receiver<String> {
        let (sender, shown) = channel();
        let (address, key) =
            (address.to_owned(), self.stage.file("screens").join(format!("{name}.key")));
        thread::spawn(move || {
            let mut screen = Screen::default();
            let mut is_watched = true;
            while is_watched {
                let see = |line| is_watched &= sender.send(line).is_ok();
                let line = quick(line_of_the_screens(quiet()));
                let _the_line_ended = screen.show(&line, &address, &key, prefix, see);
                thread::sleep(Duration::from_millis(20));
            }
        });
        shown
    }
}

fn wait_until_all_left(sensor: &Sensor) {
    let started = Instant::now();
    while sensor.waiting() > 0 {
        assert!(started.elapsed() < PATIENCE, "{} are still here", sensor.waiting());
        thread::sleep(Duration::from_millis(5));
    }
}

fn next(screen: &Receiver<String>) -> String {
    screen.recv_timeout(PATIENCE).unwrap()
}

/// The next line that is a measure.
fn next_measure(screen: &Receiver<String>) -> String {
    std::iter::repeat_with(|| next(screen)).find(|line| line.contains('/')).unwrap()
}

#[test]
fn passing_each_screen_gets_the_measures_that_it_wants() {
    let house = start(&["kitchen", "cellar"], &["hall"]);
    let (kitchen, cellar) = (house.sensor("kitchen"), house.sensor("cellar"));
    kitchen.send("temperature", "20.0").unwrap();
    wait_until_all_left(&kitchen);
    // A screen that comes late has the last measure at once.
    let screens = [house.screen("hall", "kitchen/"), house.screen("hall", "")];
    for screen in &screens {
        assert_eq!(next_measure(screen), "kitchen/temperature 20.0");
    }
    cellar.send("water", "0").unwrap();
    assert_eq!(next_measure(&screens[1]), "cellar/water 0");
    kitchen.send("temperature", "20.3").unwrap();
    for screen in &screens {
        assert_eq!(next_measure(screen), "kitchen/temperature 20.3");
    }
}

/// A sensor that burned says nothing, and that is what somebody wants to know.
#[test]
fn passing_a_sensor_that_is_gone_is_shown() {
    let house = start(&["kitchen"], &["hall"]);
    let screens = [house.screen("hall", ""), house.screen("hall", "kitchen/temperature")];
    let line = quick(line_of_the_sensors(quiet()));
    let kitchen = line.call(&house.sensors, &house.stage.key_of("kitchen")).unwrap();
    for screen in &screens {
        assert_eq!(next(screen), "kitchen is here");
    }
    drop(kitchen);
    for screen in &screens {
        assert_eq!(next(screen), "kitchen is gone");
    }
    assert_eq!(next(&house.screen("hall", "")), "kitchen is gone");
}

/// The whole demonstration, that the page shows.
#[test]
fn breaking_somebody_on_the_cable_reads_nothing_and_changes_nothing() {
    let changed = "a message was changed on the way, or is not from the other end";
    assert_eq!(
        demo::play().unwrap(),
        [
            "the screen shows the door: closed",
            "somebody holds the cable, and looks for \"closed\": nothing",
            &format!("they change a message: the line ends, {changed}"),
            "they send one twice: the line ends, a message came twice",
            "they take one away: the line ends, a message was taken on the way",
            &format!("they send one of their own: the line ends, {changed}"),
            "they call with a key of their own: not let in, this is not the key of kitchen",
            "the sensor called again each time, and the screen shows: open, closed again, open again, closed at last",
        ]
    );
}

/// Somebody strikes at each moment, on the cable of the sensor and then on that of the screen: every measure is shown, once, in its order.
#[test]
fn breaking_no_moment_is_good_to_take_an_alarm_away() {
    let said = ["20", "21", "FIRE", "22", "23"];
    let story = |moment: Moment, is_at_the_sensor: bool| {
        let house = start(&["kitchen"], &["hall"]);
        let server = if is_at_the_sensor { &house.sensors } else { &house.screens };
        let intruder = Intruder::who_waits_for(server.parse().unwrap(), moment).unwrap();
        let [sensors, screens] = if is_at_the_sensor {
            [&intruder.address, &house.screens]
        } else {
            [&house.sensors, &intruder.address]
        };
        let screen = house.screen_at("hall", screens, "kitchen/temperature");
        let kitchen = house.sensor_at("kitchen", sensors);
        // The first measure is there before the others: the screen may come between the two.
        for value in said {
            kitchen.send("temperature", value).unwrap();
            thread::sleep(Duration::from_millis(10));
        }
        let last = "kitchen/temperature 23";
        let mut shown = vec![next_measure(&screen)];
        while shown.last().is_some_and(|line| line != last) {
            shown.push(next_measure(&screen));
        }
        let all: Vec<String> =
            said.iter().map(|value| format!("kitchen/temperature {value}")).collect();
        // A screen begins with the last measure that is there when it comes in for the first time.
        assert!(all.ends_with(&shown), "{moment:?} {is_at_the_sensor}: {shown:?}");
        wait_until_all_left(&kitchen); // the answers of the hub went by the same cable
    };
    at_each_moment(12, |moment| {
        story(moment, true);
        story(moment, false);
    });
}

/// Each screen is new, and comes while the kitchen speaks: from the first measure that it shows, none is missing.
#[test]
fn breaking_a_screen_that_comes_between_two_measures_misses_none() {
    let house = start(&["kitchen"], &["hall"]);
    let kitchen = house.sensor("kitchen");
    let is_over = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            let mut value = 0;
            while !is_over.load(Ordering::Relaxed) {
                // One after the other: a sensor that says more than the hub takes gives some of them up.
                if kitchen.waiting() == 0 {
                    kitchen.send("count", &value.to_string()).unwrap();
                    value += 1;
                }
                thread::sleep(Duration::from_micros(200));
            }
        });
        let screens: Vec<_> = (0..8).map(|_| house.screen("hall", "kitchen/count")).collect();
        let shown = screens.iter().map(|screen| [(); 20].map(|()| screen.recv_timeout(PATIENCE)));
        let shown: Vec<_> = shown.flatten().collect();
        is_over.store(true, Ordering::Relaxed);
        for line in shown {
            let line = line.unwrap();
            assert!(!line.contains("lost before"), "{line}");
        }
    });
}

/// The camera says too much. The measures that come after it leave all the same.
#[test]
fn breaking_a_measure_too_long_is_refused_and_holds_nobody() {
    let house = start(&["kitchen"], &["hall"]);
    let screen = house.screen("hall", "kitchen/");
    let kitchen = house.sensor("kitchen");
    assert_eq!(next(&screen), "kitchen is here");
    kitchen.send("temperature", "20.0").unwrap();
    let refused = kitchen.send("camera", &"x".repeat(1_200)).unwrap_err();
    assert_eq!(refused.to_string(), "a message of 1247 bytes, above the limit of 1024");
    kitchen.send("temperature", "35.0 FIRE").unwrap();
    assert_eq!(next_measure(&screen), "kitchen/temperature 20.0");
    assert_eq!(next_measure(&screen), "kitchen/temperature 35.0 FIRE");
}

/// Somebody took the sensor of the kitchen home, and looks at the whole house with its key.
#[test]
fn breaking_the_key_of_a_sensor_does_not_look() {
    let house = start(&["kitchen"], &["hall"]);
    let key = house.stage.key_of("kitchen");
    let refused = line_of_the_screens(quiet()).call(&house.screens, &key).err().unwrap();
    assert!(matches!(refused, LinkError::NotLetIn(name) if name == "kitchen"));
    let refused = house.reports.next_with("not let in, ").unwrap();
    assert_eq!(refused, "not let in, nobody here is called \"kitchen\"");
    // At the door of the sensors, it asks for the measures as a screen does.
    let line = line_of_the_sensors(quiet());
    let mut thief = line.call(&house.sensors, &key).unwrap();
    thief.say(&[b"", b"", &[0; 8]]).unwrap();
    let refused = thief.hear().unwrap_err().to_string();
    assert_eq!(refused, "the other end says no: this is not a measure");
}

/// The longest measure that the hub takes: the screens show it too, and go on. One that they refused would cut all their lines, each time that they call.
#[test]
fn breaking_the_longest_measure_of_a_sensor_does_not_cut_the_screens() {
    let house = start(&["kitchen"], &["hall"]);
    let screen = house.screen("hall", "");
    let kitchen = house.sensor("kitchen");
    assert_eq!(next(&screen), "kitchen is here");
    let is_taken = |bytes: &usize| kitchen.send("temperature", &"x".repeat(*bytes)).is_ok();
    let longest = (0..=1024).rev().find(is_taken).unwrap();
    kitchen.send("door", "open").unwrap();
    let shown = format!("kitchen/temperature {}", "x".repeat(longest));
    assert_eq!(next_measure(&screen), shown);
    assert_eq!(next_measure(&screen), "kitchen/door open");
}

/// A meter that begins on a day without a line. It keeps ten thousand measures, and no hub knows that there were more.
#[test]
fn breaking_what_a_sensor_gave_up_before_its_first_call_is_told() {
    let house = start(&["kitchen", "cellar"], &["hall"]);
    let screen = house.screen("hall", "");
    let _cellar = house.sensor("cellar");
    assert_eq!(next(&screen), "cellar is here"); // the screen is there before the kitchen
    let kitchen = Arc::new(Sensor::new(&quick(line_of_the_sensors(quiet()))).unwrap());
    let given_up = 7;
    for number in 0..MOST_KEPT_MEASURES + given_up {
        kitchen.send("kwh", &number.to_string()).unwrap();
    }
    kitchen.send("door", "open").unwrap(); // the eighth one leaves for it
    let (calling, address) = (Arc::clone(&kitchen), house.sensors.clone());
    let key = house.stage.key_of("kitchen");
    thread::spawn(move || calling.deliver(&address, &key).map_err(|_| ()));
    wait_until_all_left(&kitchen);
    assert_eq!(next_measure(&screen), "kitchen/kwh 8 (8 lost before)");
    assert_eq!(next_measure(&screen), "kitchen/kwh 9");
    // Another kind has lost none.
    let door = std::iter::repeat_with(|| next(&screen)).find(|line| line.contains("door"));
    assert_eq!(door.unwrap(), "kitchen/door open");
}

/// Seventeen screens under one key: the last one takes the place of the first, and does not wait long for it.
#[test]
fn derived_a_screen_too_many_takes_the_place_of_the_oldest_one() {
    if own_share_of(1).is_none() {
        return;
    }
    let house = start(&["kitchen"], &["hall"]);
    let key = house.stage.file("screens").join("hall.key");
    let ask_for_all = |screen: &link::Link| screen.say(&[b"", b"", &[0; 8]]);
    let line = quick(line_of_the_screens(quiet()));
    let took = one_line_too_many(&line, &house.screens, &key, ask_for_all).unwrap();
    assert!(took < Duration::from_secs(3), "{took:?}");
    let reported = house.reports.next_with("hall").unwrap();
    assert_eq!(reported, "hall has 16 lines open, and its oldest one ends");
}

#[test]
fn breaking_a_device_with_a_new_name_for_each_measure_is_stopped() {
    let house = start(&["kitchen"], &["hall"]);
    let kitchen = house.sensor("kitchen");
    for number in 0..hub::MOST_KINDS_OF_A_DEVICE {
        kitchen.send(&number.to_string(), "1").unwrap();
    }
    let refused = kitchen.send("one more", "1").unwrap_err().to_string();
    assert_eq!(refused, "one more: 100 kinds of measures at most");
    kitchen.send("0", "2").unwrap();
    wait_until_all_left(&kitchen);
    // One that does not count them itself.
    let line = quick(line_of_the_sensors(quiet()));
    let mut broken = line.call(&house.sensors, &house.stage.key_of("kitchen")).unwrap();
    broken.say(&[b"start", &[0; 8], &[0; 8], b"another", b"1"]).unwrap();
    let refused = broken.hear().unwrap_err().to_string();
    assert_eq!(refused, "the other end says no: 100 kinds of measures at most");
}

#[test]
fn neutral_a_screen_that_reads_nothing_holds_nobody() {
    let house = start(&["kitchen"], &["hall", "stuck"]);
    let key = house.stage.file("screens").join("stuck.key");
    let stuck = line_of_the_screens(quiet()).call(&house.screens, &key).unwrap();
    stuck.say(&[b"", b"", &[0; 8]]).unwrap();
    let screen = house.screen("hall", "");
    let kitchen = house.sensor("kitchen");
    // Three megabytes are more than its line holds.
    let long = "x".repeat(900);
    for number in 0..3_000 {
        kitchen.send("temperature", &format!("{number} {long}")).unwrap();
    }
    let started = Instant::now();
    while !next(&screen).contains("temperature 2999 ") {}
    assert!(started.elapsed() < PATIENCE);
}

/// A device measures two things: that one is between two measures of the other is no loss.
#[test]
fn neutral_two_kinds_of_measures_do_not_count_for_each_other() {
    let house = start(&["kitchen"], &["hall"]);
    let screen = house.screen("hall", "kitchen/");
    let kitchen = house.sensor("kitchen");
    assert_eq!(next(&screen), "kitchen is here");
    let said =
        [("temperature", "20.0"), ("door", "open"), ("door", "closed"), ("temperature", "19.0")];
    for (kind, value) in said {
        kitchen.send(kind, value).unwrap();
    }
    for (kind, value) in said {
        assert_eq!(next_measure(&screen), format!("kitchen/{kind} {value}"));
    }
}

#[test]
fn inverse_a_sensor_keeps_its_measures_until_the_hub_is_there() {
    let house = start(&["kitchen"], &["hall"]);
    // Nobody is at these addresses yet.
    let places = [0, 1].map(|_| TcpListener::bind("127.0.0.1:0").unwrap());
    let addresses = places.each_ref().map(|place| place.local_addr().unwrap());
    drop(places);
    let kitchen = house.sensor_at("kitchen", &addresses[0].to_string());
    for value in ["1", "2"] {
        kitchen.send("count", value).unwrap();
    }
    thread::sleep(Duration::from_millis(50));
    assert_eq!(kitchen.waiting(), 2);
    open_doors(
        &house.stage,
        addresses.map(|address| TcpListener::bind(address).unwrap()),
        &quiet(),
    );
    wait_until_all_left(&kitchen);
    kitchen.send("count", "3").unwrap();
    let screen = house.screen_at("hall", &addresses[1].to_string(), "");
    while next_measure(&screen) != "kitchen/count 3" {}
}

/// The door was opened once, and the hub was started again since. Who looks now sees that it is open.
#[test]
fn inverse_a_hub_that_starts_again_hears_the_last_measure_of_each_kind() {
    let [first, second] = [0, 1].map(|_| start(&["kitchen"], &["hall"]));
    let kitchen = Arc::new(Sensor::new(&quick(line_of_the_sensors(quiet()))).unwrap());
    let deliver_to = |house: &House| {
        let (calling, address) = (Arc::clone(&kitchen), house.sensors.clone());
        let key = house.stage.key_of("kitchen");
        thread::spawn(move || calling.deliver(&address, &key).map_err(|_| ()))
    };
    for (kind, value) in [("door", "closed"), ("door", "open"), ("water", "0")] {
        kitchen.send(kind, value).unwrap();
    }
    let delivering = deliver_to(&first);
    wait_until_all_left(&kitchen);
    std::fs::remove_file(first.stage.key_of("kitchen")).unwrap();
    assert_eq!(delivering.join().unwrap(), Err(()));
    kitchen.send("water", "1").unwrap();
    let _delivering = deliver_to(&second);
    wait_until_all_left(&kitchen);
    let screen = second.screen("hall", "");
    let mut shown = [next(&screen), next(&screen), next(&screen)];
    shown.sort();
    assert_eq!(shown, ["kitchen is here", "kitchen/door open", "kitchen/water 1"]);
}

/// The numbers go from the sensor to the screen: what never came is told, and what comes again is shown once.
#[test]
fn derived_a_measure_counts_once_and_a_hole_is_told() {
    let house = start(&["kitchen"], &["hall"]);
    let screen = house.screen("hall", "");
    let line = quick(line_of_the_sensors(quiet()));
    let mut kitchen = line.call(&house.sensors, &house.stage.key_of("kitchen")).unwrap();
    assert_eq!(next(&screen), "kitchen is here");
    let mut measure = |start: &[u8], number: u64| {
        let number = number.to_le_bytes();
        kitchen.say(&[start, &number, &[0; 8], b"count", &[b'0' + number[0]]]).unwrap();
        assert_eq!(kitchen.hear().unwrap().unwrap(), [b"have".to_vec(), number.to_vec()]);
    };
    measure(b"monday", 0);
    let mut shown = vec![next_measure(&screen)];
    for number in [1, 1, 0, 5] {
        measure(b"monday", number);
    }
    measure(b"tuesday", 0); // the sensor was started again
    shown.extend((0..3).map(|_| next_measure(&screen)));
    assert_eq!(
        shown,
        [
            "kitchen/count 0",
            "kitchen/count 1",
            "kitchen/count 5 (3 lost before)",
            "kitchen/count 0"
        ]
    );
}

/// The line of the kitchen was cut, and the hub finds it out once the kitchen is back on another one.
#[test]
fn derived_an_old_line_that_ends_does_not_say_that_the_sensor_is_gone() {
    let house = start(&["kitchen"], &["hall"]);
    let screen = house.screen("hall", "");
    let line = quick(line_of_the_sensors(quiet()));
    let call = || line.call(&house.sensors, &house.stage.key_of("kitchen")).unwrap();
    let old = call();
    assert_eq!(next(&screen), "kitchen is here");
    let kitchen = house.sensor("kitchen");
    kitchen.send("temperature", "20.0").unwrap();
    assert_eq!(next(&screen), "kitchen/temperature 20.0");
    drop(old);
    house.reports.next_with("kitchen is gone").unwrap();
    kitchen.send("temperature", "20.3").unwrap();
    assert_eq!(next(&screen), "kitchen/temperature 20.3");
}

/// The name on a measure is that of the key: the cellar cannot speak for the kitchen.
#[test]
fn derived_a_sensor_speaks_in_its_own_name() {
    let house = start(&["cellar"], &["hall"]);
    let screen = house.screen("hall", "");
    let cellar = house.sensor("cellar");
    cellar.send("kitchen/temperature", "99").unwrap();
    assert_eq!(next_measure(&screen), "cellar/kitchen/temperature 99");
}
