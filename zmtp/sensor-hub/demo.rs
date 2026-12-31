//! One play on this computer: a sensor on the door of the kitchen, a screen in the hall, and somebody who holds the cable of the kitchen.

use std::error::Error;
use std::net::TcpListener;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::ends::{Screen, Sensor};
use crate::hub::{Door, line_of_the_screens, line_of_the_sensors, serve};
use crate::intruder::{Intruder, Play, Reader, Reports, Stage};
use crate::link::Line;

const PATIENCE: Duration = Duration::from_secs(20);
/// So that a message that is missing is seen at once.
const LONGEST_SILENCE: Duration = Duration::from_secs(1);

pub fn play() -> Result<Vec<String>, Box<dyn Error>> {
    let stage = Stage::with_keys_of(&["kitchen", "hall"])?;
    let [sensors, screens] = [TcpListener::bind("127.0.0.1:0")?, TcpListener::bind("127.0.0.1:0")?];
    let (hub, screen_address) = (sensors.local_addr()?, screens.local_addr()?.to_string());
    let (report, reports) = Reports::new();
    let quick = |line| Line { longest_silence: LONGEST_SILENCE, ..line };
    let (sensor_line, screen_line) =
        (quick(line_of_the_sensors(report.clone())), quick(line_of_the_screens(report)));
    let door = |line: &Line, listener| Door { line: line.clone(), listener, keys: stage.keys() };
    let doors = (door(&sensor_line, sensors), door(&screen_line, screens));
    thread::spawn(move || serve(doors.0, doors.1).map_err(|_| ()));

    let (seen, shown) = channel();
    let (hall_key, seen) = (stage.key_of("hall"), Mutex::new(seen));
    thread::spawn(move || {
        let mut screen = Screen::default();
        let see = |line: String| {
            if let (Some(state), Ok(seen)) = (line.strip_prefix("kitchen/door "), seen.lock()) {
                seen.send(state.to_owned()).unwrap_or_default(); // the play may be over
            }
        };
        while hall_key.exists() {
            let _the_line_ended =
                screen.show(&screen_line, &screen_address, &hall_key, "kitchen/", see);
        }
    });

    let intruder = Intruder::in_front_of(hub)?;
    let kitchen = Arc::new(Sensor::new(&sensor_line)?);
    let (calling, address, key) =
        (Arc::clone(&kitchen), intruder.address.clone(), stage.key_of("kitchen"));
    thread::spawn(move || {
        // Until the play is over.
        while key.exists() {
            let _the_line_ended = calling.deliver(&address, &key);
        }
    });
    kitchen.send("door", "closed")?;
    let mut told = vec![format!("the screen shows the door: {}", shown.recv_timeout(PATIENCE)?)];
    let found = if intruder.has_read("closed") { "it is there" } else { "nothing" };
    told.push(format!("somebody holds the cable, and looks for \"closed\": {found}"));

    let play = Play {
        stage: &stage,
        line: &sensor_line,
        reports: &reports,
        reader: Reader::Server,
        reported: "kitchen is gone: ",
        caller: "kitchen",
    };
    let mut states = ["open", "closed again", "open again", "closed at last"].into_iter();
    told.extend(
        intruder.tries(&play, || Ok(kitchen.send("door", states.next().unwrap_or_default())?))?,
    );
    let states: Result<Vec<String>, _> = (0..4).map(|_| shown.recv_timeout(PATIENCE)).collect();
    let states = states?.join(", ");
    told.push(format!("the sensor called again each time, and the screen shows: {states}"));
    Ok(told)
}
