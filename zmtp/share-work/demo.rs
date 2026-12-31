//! One play on this computer: five photos to work on, a laptop that helps, and somebody who holds the cable between them.

use std::error::Error;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use crate::giver::{Folder, line, share};
use crate::helper::help;
use crate::intruder::{Intruder, Play, Reader, Reports, Stage};
use crate::link::Line;

const PHOTOS: [&str; 5] = ["beach", "boat", "cat", "garden", "street"];
/// So that a message that is missing is seen at once.
const SHORT_SILENCE: Duration = Duration::from_secs(3);

pub fn play() -> Result<Vec<String>, Box<dyn Error>> {
    let stage = Stage::with_keys_of(&["laptop"])?;
    let (photos, results) = (stage.file("photos"), stage.file("small"));
    fs::create_dir(&photos)?;
    for photo in PHOTOS {
        fs::write(photos.join(format!("{photo}.jpg")), format!("the {photo}, large"))?;
    }
    let (report, reports) = Reports::new();
    let folder = Folder::open(&photos, &results, "webp")?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let intruder = Intruder::in_front_of(listener.local_addr()?)?;
    let line = Line { longest_silence: SHORT_SILENCE, ..line(report) };
    let (keys, desk_line) = (stage.keys(), line.clone());
    let giving = thread::spawn(move || share(&desk_line, listener, &keys, folder).map_err(|_| ()));

    // The laptop waits for a word before each photo.
    let (go, may_go) = channel::<()>();
    let may_go = std::sync::Mutex::new(may_go);
    let (address, key, place) =
        (intruder.address.clone(), stage.key_of("laptop"), stage.file("place"));
    fs::create_dir(&place)?;
    let laptop_line = line.clone();
    let helping = thread::spawn(move || {
        let shrink = |photo: &Path, small: &Path| {
            let _go = may_go.lock().map_err(|_| "the play is over")?.recv();
            let text = fs::read_to_string(photo).map_err(|error| error.to_string())?;
            fs::write(small, text.replace("large", "small")).map_err(|error| error.to_string())
        };
        help(&laptop_line, &address, &key, &place, shrink).map_err(|error| error.to_string())
    });
    go.send(())?;
    let first = reports.next_with("laptop: ")?;
    let found = if intruder.has_read("the beach") { "it is there" } else { "nothing" };
    let mut told =
        vec![first, format!("somebody holds the cable, and looks for \"the beach\": {found}")];

    let play = Play {
        stage: &stage,
        line: &line,
        reports: &reports,
        reader: Reader::Server,
        reported: "laptop is gone: ",
        caller: "laptop",
    };
    told.extend(intruder.tries(&play, || Ok(go.send(())?))?);
    let done = helping.join().map_err(|_| "the laptop stopped")??;
    let summary = giving.join().map_err(|_| "the giver stopped")?;
    let all_small = PHOTOS.iter().all(|photo| {
        let result = fs::read_to_string(results.join(format!("{photo}.jpg.webp")));
        result.is_ok_and(|text| text == format!("the {photo}, small"))
    });
    let results = if all_small && summary.is_ok() { "all are right" } else { "some are missing" };
    told.push(format!("the laptop called again each time, and did {done} photos: {results}"));
    Ok(told)
}
