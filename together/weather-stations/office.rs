//! The side of the office: it keeps what the stations send, each in its folder.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::batch::{COLUMNS, TIME_BETWEEN_MEASURES, batches_in, named, path_of, unpack};
use crate::leftovers::remove_leftovers;
use crate::whole_file::{sync_folder_of, write_whole};

pub struct Office {
    folder: PathBuf,
    /// A station that calls twice at once does not write the same file twice.
    one_at_a_time: Mutex<()>,
}

/// Why a batch is not kept.
#[derive(Debug, PartialEq, Eq)]
pub enum NotKept {
    /// It is damaged: sending it again would change nothing.
    NotGood(String),
    /// Our disk is full, or refuses to write: the station must keep it, and send it again.
    NotNow(String),
}

impl Office {
    pub fn in_folder(folder: &Path) -> Self {
        Self { folder: folder.to_owned(), one_at_a_time: Mutex::new(()) }
    }

    /// The halves of batches that a power cut left. Each station sends its own again.
    pub fn remove_leftovers(&self) -> Result<(), String> {
        let in_folder = |error| named(&self.folder, &error);
        for entry in fs::read_dir(&self.folder).map_err(in_folder)? {
            let folder = entry.map_err(in_folder)?.path();
            if folder.is_dir() {
                remove_leftovers(&folder)?;
            }
        }
        Ok(())
    }

    /// Takes the batches of a station that was let in, until it hangs up. Its name is the one of its key: it does not choose it.
    pub fn take_batches(&self, mut station: KnownPeer) -> Result<String, CallError> {
        let name = station.person().name.clone();
        let mut kept = 0;
        loop {
            let message = match station.hear("batch") {
                Ok(message) => message,
                Err(CallError::HungUp) => {
                    return Ok(format!("{name}: batches kept: {kept}"));
                }
                Err(error) => return Err(error),
            };
            match self.keep(&name, &message) {
                Ok(()) => {
                    kept += 1;
                    station.say("kept", b"")?;
                }
                Err(NotKept::NotGood(reason)) => station.say("refused-it", reason.as_bytes())?,
                Err(NotKept::NotNow(reason)) => station.say("later", reason.as_bytes())?,
            }
        }
    }

    /// A batch sent twice, because an answer was lost on the way, is kept once.
    pub fn keep(&self, name: &str, message: &[u8]) -> Result<(), NotKept> {
        let not_good = |reason: &str| NotKept::NotGood(reason.to_owned());
        let (time, batch) =
            message.split_first_chunk::<8>().ok_or_else(|| not_good("this is no batch"))?;
        let first_time = i64::from_le_bytes(*time);
        let measures = unpack(batch).map_err(|error| NotKept::NotGood(error.to_string()))?;
        if measures.first().map(|[time, ..]| *time) != Some(first_time) {
            return Err(not_good("this batch does not start at the time that it says"));
        }

        let _held = self.one_at_a_time.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = self.folder.join(name);
        let path = path_of(&folder, first_time, batch);
        if fs::read(&path).is_ok_and(|known| known == batch) {
            return Ok(());
        }
        // Once we have said that it is kept, the station throws its own away.
        let made = fs::create_dir_all(&folder).and_then(|()| sync_folder_of(&folder));
        made.map_err(|error| NotKept::NotNow(error.to_string()))?;
        write_whole(&path, batch).map_err(NotKept::NotNow)
    }
}

/// What is not in a table.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Missing {
    /// A line for each moment without a measure.
    pub holes: Vec<String>,
    /// A line for each batch that the disk has damaged since it was kept.
    pub damaged: Vec<String>,
}

/// Writes the measures of a station, the oldest first, and gives what is missing.
pub fn show(folder: &Path, mut table: impl Write) -> Result<Missing, Box<dyn Error>> {
    let batches = batches_in(folder)?;
    let longest_step_ms = 2 * i64::try_from(TIME_BETWEEN_MEASURES.as_millis())?;
    let (mut missing, mut last_time) = (Missing::default(), None);
    writeln!(table, "{}", COLUMNS.join(","))?;
    for (_, path) in batches {
        let measures = match fs::read(&path).map_err(Into::into).and_then(|batch| unpack(&batch)) {
            Ok(measures) => measures,
            Err(error) => {
                let what_to_do = "this batch cannot be read: put a copy back, or move it away";
                missing.damaged.push(named(&path, &format!("{what_to_do} ({error})")));
                continue;
            }
        };
        for measure in measures {
            let [time, ..] = measure;
            if let Some(last) = last_time.filter(|last| time - last > longest_step_ms) {
                let seconds = (time - last) / 1_000;
                missing.holes.push(format!("nothing for {seconds} s, from {last} to {time}"));
            }
            last_time = Some(time);
            writeln!(table, "{}", measure.map(|value| value.to_string()).join(","))?;
        }
    }
    table.flush()?;
    Ok(missing)
}
