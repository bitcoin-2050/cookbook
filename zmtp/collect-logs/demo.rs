//! One play on this computer: a machine that sends its log, the one that collects, and somebody who holds the cable between them.

use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use crate::collector::{line, serve};
use crate::intruder::{Intruder, Play, Reader, Reports, Stage};
use crate::link::Line;
use crate::sender::{Log, send};

const LINES: [&str; 5] = [
    "10:01 ana is in",
    "10:02 ana opens the safe",
    "10:04 ana closes the safe",
    "10:05 ana is out",
    "10:07 the light is off",
];
const PATIENCE: Duration = Duration::from_secs(20);
/// So that a message that is missing is seen at once.
const SHORT_SILENCE: Duration = Duration::from_secs(3);

pub fn play() -> Result<Vec<String>, Box<dyn Error>> {
    let stage = Stage::with_keys_of(&["web-1"])?;
    let (folder, path) = (stage.file("all-logs"), stage.file("doors.log"));
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let intruder = Intruder::in_front_of(listener.local_addr()?)?;
    let (report, reports) = Reports::new();
    let line = Line { longest_silence: SHORT_SILENCE, ..line(report) };
    let (keys, logs, collector_line) = (stage.keys(), folder.clone(), line.clone());
    thread::spawn(move || serve(&collector_line, &listener, &keys, &logs).map_err(|_| ()));

    let mut doors = File::create_new(&path)?;
    writeln!(doors, "{}", LINES[0])?;
    let mut log = Log::at(&path)?;
    log.time_between_looks = Duration::from_millis(100);
    let collected = folder.join("web-1").join(&log.name);
    let (own_line, address, key) = (line.clone(), intruder.address.clone(), stage.key_of("web-1"));
    thread::spawn(move || {
        // Until the play is over.
        while key.exists() {
            let _the_line_ended = send(&own_line, &address, &key, &mut log, |_| {});
            thread::sleep(Duration::from_millis(20));
        }
    });
    // What the collector has, once it has so many lines.
    let wait_for = |count: usize| -> Result<String, Box<dyn Error>> {
        let started = Instant::now();
        while started.elapsed() < PATIENCE {
            let text = fs::read_to_string(&collected).unwrap_or_default();
            if text.lines().count() >= count {
                return Ok(text);
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err("the lines do not come".into())
    };

    let mut told = vec![format!("the collector has: {}", wait_for(1)?.trim_end())];
    let found = if intruder.has_read("ana is") { "it is there" } else { "nothing" };
    told.push(format!("somebody holds the cable, and looks for \"ana is\": {found}"));
    let play = Play {
        stage: &stage,
        line: &line,
        reports: &reports,
        reader: Reader::Server,
        reported: "web-1 is gone: ",
        caller: "web-1",
    };
    let mut later = LINES.iter().skip(1);
    told.extend(
        intruder.tries(&play, || {
            Ok(writeln!(doors, "{}", later.next().copied().unwrap_or_default())?)
        })?,
    );
    let text = wait_for(LINES.len())?;
    told.push("the sender called again each time, and the collector has:".to_owned());
    told.extend(text.lines().map(str::to_owned));
    Ok(told)
}
