//! At the two ends of the hub: a device that measures, and a screen that shows.

#![allow(dead_code, reason = "a device takes a part of it, and a screen another")]

use std::collections::{HashMap, VecDeque};
use std::error::Error;
use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::hub::{MOST_KINDS_OF_A_DEVICE, Measure};
use crate::link::{Line, Link, LinkError};
use crate::recent::{Place, number_in};

/// How long the hub may take to say that it has a measure.
const PATIENCE: Duration = Duration::from_secs(10);
/// What a device keeps while the hub is away. Beyond, it gives up the oldest, and the screens are told how many.
pub const MOST_KEPT_MEASURES: usize = 10_000;
/// How many leave before the first answer comes: after a night without a line, all of them take a moment, and not an hour.
const MEASURES_AT_ONCE: usize = 100;
const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);

/// A device. It keeps each measure until the hub has it.
pub struct Sensor {
    line: Line,
    /// Drawn when the device starts, because its numbers begin again then.
    start: [u8; 8],
    kept: Mutex<Kept>,
    added: Condvar,
}

#[derive(Default)]
struct Kept {
    waiting: VecDeque<Waiting>,
    count: u64,
    /// The number of the next measure of each kind.
    numbers: HashMap<String, u64>,
    /// The last measure of each kind that the hub had. A hub that is started again has forgotten them.
    had: HashMap<String, Waiting>,
}

#[derive(Clone)]
struct Waiting {
    /// Among all those of this device.
    place: u64,
    kind: String,
    number: u64,
    value: String,
}

impl Sensor {
    pub fn new(line: &Line) -> Result<Self, Box<dyn Error>> {
        let mut start = [0; 8];
        getrandom::fill(&mut start)?;
        let (kept, added) = (Mutex::default(), Condvar::new());
        Ok(Self { line: line.clone(), start, kept, added })
    }

    /// Takes a measure, that leaves as soon as the hub is there, and comes back at once. An error is about this measure alone: it is not
    /// kept, and those that come next do not wait behind it.
    pub fn send(&self, kind: &str, value: &str) -> Result<(), LinkError> {
        self.line.check(&self.words_of(&[0; 8], &[0; 8], kind, value))?;
        let mut kept = self.lock();
        if !kept.numbers.contains_key(kind) && kept.numbers.len() == MOST_KINDS_OF_A_DEVICE {
            let reason = format!("{kind}: {MOST_KINDS_OF_A_DEVICE} kinds of measures at most");
            return Err(LinkError::Here(reason));
        }
        let next = kept.numbers.entry(kind.to_owned()).or_default();
        let number = *next;
        *next += 1;
        if kept.waiting.len() == MOST_KEPT_MEASURES {
            kept.waiting.pop_front();
        }
        let (kind, value, place) = (kind.to_owned(), value.to_owned(), kept.count);
        kept.waiting.push_back(Waiting { place, kind, number, value });
        kept.count += 1;
        self.added.notify_all();
        Ok(())
    }

    /// How many the hub does not have yet. A program that ends waits for zero.
    pub fn waiting(&self) -> usize {
        self.lock().waiting.len()
    }

    /// Calls the hub, and gives it what waits here and what comes, until the line ends. Call it again then, for ever, in a thread.
    pub fn deliver(&self, address: &str, key_file: &Path) -> Result<(), Box<dyn Error>> {
        let mut hub = self.line.call(address, key_file)?;
        // A door that was opened last week is still open, for a hub that begins today.
        let last_ones: Vec<Waiting> = self.lock().had.values().cloned().collect();
        self.give(&mut hub, last_ones)?;
        loop {
            let measures = self.next_ones();
            if measures.is_empty() {
                check_that_it_is_there(&mut hub)?;
            }
            self.give(&mut hub, measures)?;
        }
    }

    /// Says all of them, then hears that the hub has each one.
    fn give(&self, hub: &mut Link, measures: Vec<Waiting>) -> Result<(), LinkError> {
        // For each kind, the number that comes after those that a hub had. A greater one shows how many were given up in between.
        let mut next_numbers: HashMap<String, u64> =
            self.lock().had.iter().map(|(kind, last)| (kind.clone(), last.number + 1)).collect();
        for Waiting { kind, number, value, .. } in &measures {
            let next = next_numbers.insert(kind.clone(), number + 1).unwrap_or_default();
            let given_up = number.saturating_sub(next);
            let (number, given_up) = (number.to_le_bytes(), given_up.to_le_bytes());
            hub.say(&self.words_of(&number, &given_up, kind, value))?;
        }
        for measure in measures {
            let answer = hub.hear_within(PATIENCE)?.ok_or(LinkError::HungUp)?;
            if answer != [b"have".as_slice(), &measure.number.to_le_bytes()] {
                return Err(LinkError::NotTheOtherEnd);
            }
            // Those before it are gone, those that were too many included.
            let mut kept = self.lock();
            while kept.waiting.front().is_some_and(|waiting| waiting.place <= measure.place) {
                kept.waiting.pop_front();
            }
            kept.had.insert(measure.kind.clone(), measure);
        }
        Ok(())
    }

    fn words_of<'words>(
        &'words self,
        number: &'words [u8],
        given_up: &'words [u8],
        kind: &'words str,
        value: &'words str,
    ) -> [&'words [u8]; 5] {
        [&self.start, number, given_up, kind.as_bytes(), value.as_bytes()]
    }

    /// Those that wait, once there is one, or none after a while.
    fn next_ones(&self) -> Vec<Waiting> {
        let is_nothing_there = |kept: &mut Kept| kept.waiting.is_empty();
        let waited =
            self.added.wait_timeout_while(self.lock(), TIME_BETWEEN_LOOKS, is_nothing_there);
        let (kept, _) = waited.unwrap_or_else(PoisonError::into_inner);
        kept.waiting.iter().take(MEASURES_AT_ONCE).cloned().collect()
    }

    /// A thread that stopped left the list whole.
    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A door that opens once a month must not find out then that its line was cut weeks ago.
fn check_that_it_is_there(hub: &mut Link) -> Result<(), LinkError> {
    match hub.hear_within(Duration::ZERO) {
        Err(LinkError::NothingSaid) => Ok(()),
        Ok(Some(_)) => Err(LinkError::NotTheOtherEnd),
        Ok(None) => Err(LinkError::HungUp),
        Err(error) => Err(error),
    }
}

/// A screen, and what it has seen. Keep it from one call to the next: then nothing is missing, and nothing comes twice.
#[derive(Default)]
pub struct Screen {
    place: Place,
    /// The start of the sensor and the last number, for each kind of measure.
    seen: HashMap<String, (Vec<u8>, u64)>,
}

impl Screen {
    /// Calls the hub, and gives to `see` a line for each measure whose name starts with `prefix`, until the line ends.
    pub fn show(
        &mut self,
        line: &Line,
        address: &str,
        key_file: &Path,
        prefix: &str,
        mut see: impl FnMut(String),
    ) -> Result<(), Box<dyn Error>> {
        let mut hub = line.call(address, key_file)?;
        hub.say(&[prefix.as_bytes(), &self.place.start, &self.place.next.to_le_bytes()])?;
        while let Some(message) = hub.hear()? {
            match message.iter().map(Vec::as_slice).collect::<Vec<_>>().as_slice() {
                [b"from here", start, next] => self.place = Place::read(start, next)?,
                [b"measure", next, what, value, start, number, given_up] => {
                    let (what, value) = (str::from_utf8(what)?.to_owned(), str::from_utf8(value)?);
                    let (value, start) = (value.to_owned(), start.to_vec());
                    let (number, given_up) = (number_in(number)?, number_in(given_up)?);
                    let measure = Measure { what, value, start, number, given_up };
                    if let Some(line) = self.line_of(measure) {
                        see(line);
                    }
                    self.place.next = number_in(next)?;
                }
                _ => return Err(LinkError::NotTheOtherEnd.into()),
            }
        }
        Ok(())
    }

    /// The sensor counts its measures, and this counts them again at the other end: whatever happened in between, a hole is told.
    fn line_of(&mut self, measure: Measure) -> Option<String> {
        let Measure { what, value, start, number, given_up } = measure;
        let lost = match self.seen.get(&what) {
            Some((known_start, last)) if *known_start == start => {
                number.checked_sub(*last)?.checked_sub(1)? // none: it was shown already
            }
            _ => given_up, // the first one that we see of this start
        };
        let shown = match what.strip_suffix('/') {
            Some(device) => format!("{device} {value}"),
            None if lost > 0 => format!("{what} {value} ({lost} lost before)"),
            None => format!("{what} {value}"),
        };
        self.seen.insert(what, (start, number));
        Some(shown)
    }
}
