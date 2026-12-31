//! A week of train-407: on Wednesday a signal is passed at danger. Then come those who would rather that it had not been.

use std::fs;
use std::path::PathBuf;

use crate::clock::{SECONDS_IN_A_DAY, seconds_of};
use crate::recorder::{Kind, Recorder, around, inquire};
use crate::signed_pages::{Seal, page_file};
use crate::told;
use crate::workshop::Workshop;

pub const TRAIN: &str = "train-407";
pub const MONDAY: &str = "2027-03-01 05:40";
pub const DAYS: u64 = 5;

pub fn recorder(workshop: &Workshop, folder: &str, train: &str) -> Result<Recorder, String> {
    Recorder::open(&workshop.stage.at(folder), train)
}

/// Five days of a train, each closed in the evening. Gives the seals of the evenings.
pub fn week(workshop: &Workshop, folder: &str, train: &str) -> Result<Vec<Seal>, String> {
    let mut recorder = recorder(workshop, folder, train)?;
    let mut seals = Vec::new();
    for day in 0..DAYS {
        let morning = seconds_of(MONDAY)? + day * SECONDS_IN_A_DAY;
        for (after, kind, text) in events_of(day) {
            recorder.note(morning + after, kind, text)?;
        }
        seals.extend(recorder.close_day(&workshop.key)?);
    }
    Ok(seals)
}

/// The seconds after the train starts, and what happens then.
fn events_of(day: u64) -> Vec<(u64, Kind, &'static str)> {
    let mut events = vec![
        (0, Kind::Ordinary, "cab 1 in service, driver 5521"),
        (1_260, Kind::Ordinary, "departure, 214 tonnes"),
    ];
    if day == 2 {
        events.extend([
            (31_890, Kind::Ordinary, "signal 214 seen at caution, 92 km/h"),
            (31_927, Kind::Emergency, "signal 214 passed at danger, 61 km/h"),
            (31_928, Kind::Emergency, "emergency brake, by the system"),
            (31_946, Kind::Ordinary, "standstill, 188 m after signal 214"),
        ]);
    }
    events.push((52_200, Kind::Ordinary, "cab 1 out of service"));
    events
}

pub fn play() -> Result<Vec<String>, String> {
    let depot = Workshop::open("train-recorder")?;
    let seals = week(&depot, "train-407", TRAIN)?;
    let public = depot.public_key();
    let folder = depot.stage.at("train-407");
    let last = seals.last().ok_or("a week without a page")?;
    let answer = |folder: &PathBuf| -> Result<String, String> {
        let told = told(&inquire(folder, TRAIN, &public, Some(last))?);
        Ok(told.replace('\n', "\n    "))
    };
    let mut said = vec![format!("the inquiry, six months later:\n    {}", answer(&folder)?)];
    said.push("what happened on Wednesday around 14:32:".to_owned());
    for event in around(&folder, TRAIN, &public, "2027-03-03 14:32", 1)?.0 {
        said.push(format!("    {event}"));
    }
    said.push(String::new());

    let changed = depot.copy_pages("train-407", "changed", 1..=DAYS)?;
    let page = page_file(&changed, 3);
    let bytes = fs::read(&page).map_err(|error| error.to_string())?;
    let caution = String::from_utf8_lossy(&bytes).find("61 km/h").ok_or("no speed in the page")?;
    let mut slower = bytes.clone();
    slower[caution] = b'3';
    fs::write(&page, slower).map_err(|error| error.to_string())?;
    said.push(format!("somebody makes 31 km/h of 61:\n    {}", answer(&changed)?));

    let without = depot.copy_pages("train-407", "without", (1..=DAYS).filter(|page| *page != 3))?;
    said.push(format!("they take Wednesday away:\n    {}", answer(&without)?));

    let shorter = depot.copy_pages("train-407", "shorter", 1..=2)?;
    said.push(format!("they bring the disk of Tuesday evening:\n    {}", answer(&shorter)?));

    week(&depot, "train-408", "train-408")?;
    let other = depot.copy_pages("train-407", "other", 1..=DAYS)?;
    let theirs = page_file(&depot.stage.at("train-408"), 1);
    fs::copy(theirs, page_file(&other, 3)).map_err(|error| error.to_string())?;
    said.push(format!("they put a quiet day of train-408 there:\n    {}", answer(&other)?));
    Ok(said)
}
