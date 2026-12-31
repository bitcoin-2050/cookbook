//! The side of the station: it measures whatever happens, and sends when it can.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bitcoin2050_private_line::{Caller, KnownPeer, Person};

use crate::batch::{COLUMNS, Measure, TIME_BETWEEN_MEASURES, batches_in, named, pack, path_of};
use crate::nodes::note;
use crate::whole_file::{open_ours, write_whole};

use crate::held_file;

/// A minute.
const MEASURES_PER_BATCH: usize = 60;
const COLUMN_BYTES: usize = size_of::<i64>();
const MEASURE_BYTES: usize = COLUMNS.len() * COLUMN_BYTES;
/// A disk writes so many bytes at once, or none of them.
const SECTOR_BYTES: usize = 512;
/// The room of a measure in the file: 32 bytes, 64, 128. So none lies across two sectors, and a power cut leaves it whole, or as zeros.
const PLACE_BYTES: usize = MEASURE_BYTES.next_power_of_two();
const _: () = assert!(PLACE_BYTES <= SECTOR_BYTES, "a measure has 64 columns at most");
/// When the disk of the station refuses a batch, the measures stay in memory: these at most, three hours.
const MOST_MEASURES_IN_MEMORY: usize = 180 * MEASURES_PER_BATCH;
/// Between two looks at what waits, and between two calls of an office that does not answer.
const SHORTEST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

pub struct Station {
    /// Where the office answers.
    pub address: String,
    pub caller: Caller,
    pub office: Person,
    /// The batches that wait.
    pub folder: PathBuf,
}

/// Calls `measure` every second, for ever, and writes a batch each minute.
pub fn measure_for_ever(folder: &Path, measure: fn(i64) -> Measure) -> Result<(), String> {
    let mut minute = Minute::open(folder)?;
    measure_and_write(measure, move |measure| {
        if let Err(error) = minute.add(measure) {
            note(format_args!("{error}; trying again in a minute"));
        }
    })
}

/// The disk has a thread of its own: a memory card may take several seconds for a batch, and nothing would be measured meanwhile.
pub(crate) fn measure_and_write(
    measure: fn(i64) -> Measure,
    write: impl FnMut(Measure) + Send + 'static,
) -> Result<(), String> {
    let (taken, to_write) = channel();
    thread::spawn(move || to_write.into_iter().for_each(write));
    let mut next_measure = Instant::now();
    loop {
        let measure = measure(milliseconds_since_1970());
        taken.send(measure).map_err(|_| "nobody writes the measures any more".to_owned())?;
        next_measure = turn_after(next_measure, Instant::now());
        thread::sleep(next_measure.saturating_duration_since(Instant::now()));
    }
}

/// The measures that do not make a batch yet. Each is in a file as soon as it is taken: a station that is stopped, for a new version for example, finds
/// them when it starts again. The system brings the file to the disk by itself, twice a minute, which spares a memory card.
pub struct Minute {
    folder: PathBuf,
    measures: Vec<Measure>,
    file: File,
    /// How many of them the file has, the first ones.
    count_in_file: usize,
}

impl Minute {
    /// What the station before us had measured becomes a batch of its own, however short.
    pub fn open(folder: &Path) -> Result<Self, String> {
        let path = folder.join("minute");
        let in_file = |error| named(&path, &error);
        // We never make a link: somebody put it there, to a file that they want to lose.
        if path.is_symlink() {
            fs::remove_file(&path).map_err(in_file)?;
        }
        let mut options = File::options();
        let mut file = open_ours(&path, options.read(true).write(true)).map_err(in_file)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(in_file)?;
        // A power cut may leave a piece of a measure at the end: it is not one.
        let (places, _piece) = bytes.as_chunks::<PLACE_BYTES>();
        let measures: Vec<Measure> = places.iter().filter_map(measure_in).collect();
        let lost = places.len() - measures.len();
        if lost > 0 {
            note(named(&path, &format!("measures that a power cut has taken: {lost}")));
        }
        let count_in_file = places.len();
        let mut minute = Self { folder: folder.to_owned(), measures, file, count_in_file };
        minute.finish()?;
        Ok(minute)
    }

    pub fn add(&mut self, measure: Measure) -> Result<(), String> {
        self.measures.push(measure);
        self.write().ok(); // the disk is full: the memory has it, and the next turn writes both
        if !self.measures.len().is_multiple_of(MEASURES_PER_BATCH) {
            return Ok(());
        }
        if self.measures.len() > MOST_MEASURES_IN_MEMORY {
            self.measures.drain(..MEASURES_PER_BATCH);
            self.count_in_file = 0;
        }
        self.finish()
    }

    /// Each has its place in the file: half a measure, that a full disk left there, goes away under the whole one.
    fn write(&mut self) -> io::Result<()> {
        for measure in &self.measures[self.count_in_file..] {
            let place = self.count_in_file * PLACE_BYTES;
            let mut bytes = [0; PLACE_BYTES];
            bytes[..MEASURE_BYTES].copy_from_slice(measure.map(i64::to_le_bytes).as_flattened());
            self.file.seek(SeekFrom::Start(place as u64))?;
            self.file.write_all(&bytes)?;
            self.count_in_file += 1;
        }
        Ok(())
    }

    /// The batch is on the disk before its measures leave the file. Stopped in between, we write the same batch again, and the office keeps it once.
    fn finish(&mut self) -> Result<(), String> {
        keep_until_sent(&self.folder, &self.measures)?;
        self.file.set_len(0).map_err(|error| named(&self.folder, &error))?;
        self.measures.clear();
        self.count_in_file = 0;
        Ok(())
    }
}

/// Nothing where the file has zeros: it had its new size when the power failed, and the disk no time for the rest. As a measure, they would be 0.00 °C,
/// in 1970, and signed.
fn measure_in(place: &[u8; PLACE_BYTES]) -> Option<Measure> {
    let mut measure = [0; COLUMNS.len()];
    for (value, bytes) in measure.iter_mut().zip(place.as_chunks().0) {
        *value = i64::from_le_bytes(*bytes);
    }
    let [time_ms, ..] = measure;
    (time_ms != 0).then_some(measure)
}

/// When to measure next. A computer that was asleep for an hour leaves a hole of an hour: it does not make up for the turns that it missed, with
/// thousands of measures of the same instant.
pub fn turn_after(turn: Instant, now: Instant) -> Instant {
    let next = turn + TIME_BETWEEN_MEASURES;
    if next < now { now } else { next }
}

fn milliseconds_since_1970() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// A batch is a file, whose name starts with the time of its first measure: the next one to send is the first by this number.
pub fn keep_until_sent(folder: &Path, batch: &[Measure]) -> Result<(), String> {
    let Some([first_time, ..]) = batch.first() else { return Ok(()) };
    let packed = pack(batch);
    write_whole(&path_of(folder, *first_time, &packed), &packed)
}

/// What was done with the batches that waited.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sent {
    pub kept: usize,
    pub refused: usize,
}

/// Looks at what waits, for ever, and sends it.
pub fn send_for_ever(station: &Station) -> ! {
    let mut pause = SHORTEST_PAUSE;
    loop {
        match station.send_waiting() {
            Ok(sent) => {
                if sent != Sent::default() {
                    let Sent { kept, refused } = sent;
                    note(format_args!("batches sent: {kept}, refused and put aside: {refused}"));
                }
                pause = SHORTEST_PAUSE;
            }
            Err(error) => {
                let waiting = batches_in(&station.folder).map_or(0, |batches| batches.len());
                note(format_args!("batches waiting here: {waiting}, {error}"));
                pause = (2 * pause).min(LONGEST_PAUSE);
            }
        }
        thread::sleep(pause);
    }
}

impl Station {
    /// Sends what waits, the oldest first. A batch leaves the station once the office says that it is on its disk. One that our own disk no longer gives
    /// stays, for the next time, and the others do not wait behind it: it is told at the end.
    pub fn send_waiting(&self) -> Result<Sent, Box<dyn Error>> {
        let mut sent = Sent::default();
        let mut unreadable = None;
        let mut office = None;
        for (first_time, path) in batches_in(&self.folder)? {
            let batch = match fs::read(&path) {
                Ok(batch) => batch,
                Err(error) => {
                    unreadable.get_or_insert_with(|| named(&path, &error));
                    continue;
                }
            };
            // Nobody is called when there is nothing to say.
            let office = match &mut office {
                Some(office) => office,
                None => office.insert(self.caller.call(&self.address, &self.office)?),
            };
            if send_one(office, first_time, &path, &batch)? {
                sent.kept += 1;
            } else {
                sent.refused += 1;
            }
        }
        if let Some(office) = office {
            office.hang_up()?;
        }
        match unreadable {
            Some(error) => {
                let Sent { kept, refused } = sent;
                Err(format!("sent: {kept}, refused: {refused}, and this disk does not give all of them: {error}").into())
            }
            None => Ok(sent),
        }
    }
}

/// Whether the office has kept it. An error leaves the batch where it is, for the next call.
fn send_one(
    office: &mut KnownPeer,
    first_time: i64,
    path: &Path,
    batch: &[u8],
) -> Result<bool, Box<dyn Error>> {
    office.say("batch", &[&first_time.to_le_bytes()[..], batch].concat())?;
    let (word, reason) = office.hear_any()?;
    let reason = String::from_utf8_lossy(&reason);
    match word.as_str() {
        "kept" => {
            fs::remove_file(path)?;
            Ok(true)
        }
        // This batch is not good, and never will be: somebody must look at it, and the others do not wait behind it.
        "refused-it" => {
            note(named(path, &reason));
            held_file::rename(path, path.with_extension("refused"))?;
            Ok(false)
        }
        // The batch is good, and the office is not ready: its disk is full, for example.
        "later" => Err(format!("the office cannot keep them now: {reason}").into()),
        other => Err(format!("the office said {other:?}").into()),
    }
}
