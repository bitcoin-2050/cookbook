//! The centre: it keeps each index of each meter once, says so when it is on the disk, and closes a day with each post.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use bitcoin2050_private_line::{CallError, KnownPeer};
use bitcoin2050_swiftsync::SharedSecret;

use crate::lists::Printer;
use crate::readings::{Contradiction, DaySums, Reading, SECONDS_IN_A_QUARTER};
use crate::things::{KeptOpen, Key, NotDone, NotOpened, Thing, Things, key_of};
use crate::whole_lines::{Wait, WholeLines};

/// Both ends say it: another program with the same keys is not this one.
pub const PURPOSE: &str = "meters of my-network v1";
pub const SECRET_BYTES: usize = 64;
/// The folder of the things, in that of the centre.
const READINGS: &str = "readings";
/// What the text of a thing begins with: a reading, or a day that was closed.
const READING: &str = "reading";
const CLOSED: &str = "closed";

/// What became of the readings of a message.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub new: u64,
    /// Said before, with the same index.
    pub known: u64,
    pub contradicted: Vec<Contradiction>,
}

type Days = HashMap<(String, u32), DaySums>;

pub struct Centre {
    things: KeptOpen,
    /// Drawn at each start, and told to the posts alone: without it, nobody prepares two lists that differ under the same sums.
    secret: [u8; SECRET_BYTES],
    printer: Printer,
    /// The sums of each day of each post. Nothing at the start and after a failure of the disk: then they are made again from the folder.
    days: Option<Days>,
    alarms: WholeLines,
    known_alarms: BTreeSet<String>,
}

fn key_of_reading(post: &str, reading: Reading) -> Key {
    // Each post has a place of its own: whoever steals the key of one says nothing of the meters of another.
    key_of(format!("{READING} {post} {} {}", reading.meter, reading.quarter).as_bytes())
}

fn thing_of(post: &str, reading: Reading) -> Thing {
    let text = format!("{READING} {post} {} {}", reading.meter, reading.quarter);
    Thing { number: reading.index_wh, text: text.into_bytes() }
}

/// What a thing says, its post first.
enum Said {
    Reading(String, Reading),
    Closed(String, u32, u64),
}

impl Said {
    fn read(thing: &Thing) -> Option<Self> {
        let (kind, rest) = str::from_utf8(&thing.text).ok()?.split_once(' ')?;
        let (rest, last) = rest.rsplit_once(' ')?;
        let last = last.parse().ok()?;
        if kind == CLOSED {
            return Some(Self::Closed(rest.to_owned(), last, thing.number));
        }
        let (post, meter) = rest.rsplit_once(' ')?;
        let reading = Reading { meter: meter.parse().ok()?, quarter: last, index_wh: thing.number };
        (kind == READING).then(|| Self::Reading(post.to_owned(), reading))
    }
}

/// The first and the last reading of a meter in a day, and its extreme indexes. The readings come in any order.
#[derive(Debug, PartialEq, Eq)]
pub struct DayOfMeter {
    first: Reading,
    last: Reading,
    lowest_wh: u64,
    highest_wh: u64,
}

impl DayOfMeter {
    fn of(reading: Reading) -> Self {
        let index_wh = reading.index_wh;
        Self { first: reading, last: reading, lowest_wh: index_wh, highest_wh: index_wh }
    }

    fn see(&mut self, reading: Reading) {
        if reading.quarter < self.first.quarter {
            self.first = reading;
        }
        if reading.quarter > self.last.quarter {
            self.last = reading;
        }
        self.lowest_wh = self.lowest_wh.min(reading.index_wh);
        self.highest_wh = self.highest_wh.max(reading.index_wh);
    }

    /// Nothing for an index that went back: the meter was replaced that day, and the difference of two meters is no energy.
    fn energy_wh(&self) -> Option<u64> {
        let only_goes_up =
            self.lowest_wh == self.first.index_wh && self.highest_wh == self.last.index_wh;
        only_goes_up.then(|| self.highest_wh - self.lowest_wh)
    }
}

/// A day of a post, as `table` shows it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DayOfPost {
    pub readings: u64,
    pub meters: BTreeMap<u64, DayOfMeter>,
    /// How many readings there were when both ends had the same.
    pub closed_with: Option<u64>,
}

impl DayOfPost {
    pub fn is_closed(&self) -> bool {
        self.closed_with == Some(self.readings)
    }

    /// Without the meters that went back.
    pub fn energy_wh(&self) -> u64 {
        self.meters.values().filter_map(DayOfMeter::energy_wh).sum()
    }

    /// The meters whose index was lower than before: somebody has to look at them.
    pub fn that_went_back(&self) -> Vec<u64> {
        let went_back = self.meters.iter().filter(|(_, day)| day.energy_wh().is_none());
        went_back.map(|(meter, _)| *meter).collect()
    }
}

impl Centre {
    /// The first time makes the folder.
    pub fn open(folder: &Path) -> Result<Self, String> {
        Self::with(folder, Things::open_or_make(&folder.join(READINGS), READINGS))
    }

    /// The readings must be there: a name with a wrong letter would open an empty folder, and show an empty table.
    pub fn open_existing(folder: &Path) -> Result<Self, String> {
        Self::with(folder, Things::open(&folder.join(READINGS), READINGS))
    }

    fn with(folder: &Path, things: Result<Things, NotOpened>) -> Result<Self, String> {
        let things = things.map_err(|why| format!("{}: {why}", folder.display()))?;
        let secret = SharedSecret::from_operating_system().map_err(|error| error.to_string())?;
        let (alarms, lines) = WholeLines::open(&folder.join("alarms.txt"))?;
        Ok(Self {
            things: KeptOpen::new(things),
            secret: *secret.as_bytes(),
            printer: Printer::with_secret(&secret),
            days: None,
            alarms,
            known_alarms: lines.lines().map(str::to_owned).collect(),
        })
    }

    #[cfg(test)]
    pub fn printer(&self) -> &Printer {
        &self.printer
    }

    /// Goes through everything that is kept.
    fn each(&mut self, mut see: impl FnMut(Said)) -> Result<(), String> {
        let mut unread = 0_u64;
        let walked = self.things.with(|things| {
            things.now()?.each(|_, thing| match Said::read(&thing) {
                Some(said) => see(said),
                None => unread += 1,
            })
        });
        walked.map_err(|why| why.to_string())?;
        if unread > 0 {
            return Err(match unread {
                1 => "1 thing of this folder is no reading".to_owned(),
                _ => format!("{unread} things of this folder are no readings"),
            });
        }
        Ok(())
    }

    fn days(&mut self) -> Result<&mut Days, String> {
        if self.days.is_none() {
            let (mut days, printer) = (Days::new(), self.printer.clone());
            self.each(|said| {
                if let Said::Reading(post, reading) = said {
                    days.entry((post, reading.day())).or_default().add(reading, &printer);
                }
            })?;
            self.days = Some(days);
        }
        self.days.as_mut().ok_or_else(|| "the sums are not made".to_owned())
    }

    /// Keeps what is new, in one step: all of it is on the disk when this comes back, or nothing is. An index that contradicts the one that is
    /// kept replaces nothing, and makes an alarm.
    pub fn keep(
        &mut self,
        post: &str,
        readings: &[Reading],
        now_seconds: u64,
    ) -> Result<Kept, String> {
        let is_to_come =
            |reading: &&Reading| reading.seconds() > now_seconds + SECONDS_IN_A_QUARTER;
        if let Some(reading) = readings.iter().find(is_to_come) {
            return Err(format!("{reading}: this hour has not come yet"));
        }
        self.days()?;
        let keys: Vec<Key> =
            readings.iter().map(|reading| key_of_reading(post, *reading)).collect();
        let outcome = self.things.with(|things| {
            let (mut kept, mut put) = (Kept::default(), HashMap::new());
            for ((key, reading), there) in keys.iter().zip(readings).zip(things.get_all(&keys)?) {
                let in_this_message = put.get(key).map(|reading: &Reading| reading.index_wh);
                match there.map(|thing| thing.number).or(in_this_message) {
                    None => {
                        put.insert(*key, *reading);
                    }
                    Some(kept_wh) if kept_wh == reading.index_wh => kept.known += 1,
                    Some(kept_wh) => {
                        kept.contradicted.push(Contradiction { said: *reading, kept_wh });
                    }
                }
            }
            kept.new = put.len() as u64;
            if !put.is_empty() {
                let new = put.iter().map(|(key, reading)| (*key, thing_of(post, *reading)));
                things.change(&[], new.collect())?;
            }
            Ok((kept, put))
        });
        let (kept, put) = outcome.map_err(|why| self.failed(&why))?;
        let printer = self.printer.clone();
        let days = self.days()?;
        for reading in put.into_values() {
            days.entry((post.to_owned(), reading.day())).or_default().add(reading, &printer);
        }
        for contradiction in &kept.contradicted {
            self.alarm(&format!("{post}: {contradiction}"))?;
        }
        Ok(kept)
    }

    /// After a failure of the disk, nobody knows whether the step is there: the sums are made again from what is.
    fn failed(&mut self, why: &NotDone) -> String {
        self.days = None;
        format!("nothing is sure, say it again: {why}")
    }

    /// A post that repeats a wrong index every evening makes one line of it.
    fn alarm(&mut self, line: &str) -> Result<(), String> {
        if !self.known_alarms.contains(line) {
            self.alarms.add(&format!("{line}\n"), Wait::ForTheDisk)?;
            self.known_alarms.insert(line.to_owned());
        }
        Ok(())
    }

    /// Compares a day with the sums of its post. Equal, the day is closed. Otherwise gives ours, for the post to find what differs.
    pub fn close(&mut self, post: &str, day: u32, theirs: &str) -> Result<Option<String>, String> {
        let ours = self.days()?.get(&(post.to_owned(), day)).cloned().unwrap_or_default();
        let (differs, _) = ours.against(theirs).ok_or("these are no sums of a day")?;
        if ours.count() == 0 && !differs.contains(&true) {
            return Err("nobody has a reading of this day".to_owned());
        }
        if differs.contains(&true) {
            return Ok(Some(ours.text()));
        }
        let text = format!("{CLOSED} {post} {day}").into_bytes();
        let (key, closed) = (key_of(&text), Thing { number: ours.count(), text });
        let outcome = self.things.with(|things| match things.get(&key)? {
            Some(before) if before == closed => Ok(()),
            before => {
                let taken: Vec<Key> = before.map(|_| key).into_iter().collect();
                things.change(&taken, vec![(key, closed)]).map(drop)
            }
        });
        outcome.map_err(|why| self.failed(&why))?;
        Ok(None)
    }

    /// Every day of every post.
    pub fn table(&mut self) -> Result<BTreeMap<(u32, String), DayOfPost>, String> {
        let mut table: BTreeMap<(u32, String), DayOfPost> = BTreeMap::new();
        self.each(|said| match said {
            Said::Reading(post, reading) => {
                let day = table.entry((reading.day(), post)).or_default();
                day.readings += 1;
                let meter = day.meters.entry(reading.meter);
                meter.or_insert_with(|| DayOfMeter::of(reading)).see(reading);
            }
            Said::Closed(post, day, readings) => {
                table.entry((day, post)).or_default().closed_with = Some(readings);
            }
        })?;
        Ok(table)
    }
}

/// Answers everything that a post says in a call, and gives how many readings were new. Its name comes from its key.
pub fn answer_a_post(
    centre: &Mutex<Centre>,
    post: &mut KnownPeer,
    now: impl Fn() -> Result<u64, String>,
) -> Result<u64, CallError> {
    let hold = || centre.lock().unwrap_or_else(PoisonError::into_inner);
    let name = post.person().name.clone();
    let secret = hold().secret;
    post.say("secret", &secret)?;
    let mut new = 0;
    loop {
        let (word, bytes) = match post.hear_any() {
            Err(CallError::HungUp) => return Ok(new),
            heard => heard?,
        };
        let answer = match word.as_str() {
            "readings" => Reading::from_message(&bytes)
                .ok_or_else(|| "these are no readings".to_owned())
                .and_then(|readings| hold().keep(&name, &readings, now()?))
                .map(|kept| {
                    new += kept.new;
                    ("kept", text_of(&kept))
                }),
            "close" => day_and_sums(&bytes)
                .ok_or_else(|| "these are no sums of a day".to_owned())
                .and_then(|(day, sums)| hold().close(&name, day, sums))
                .map(|ours| ours.map_or(("closed", String::new()), |ours| ("differs", ours))),
            _ => Err("readings, or a day to close".to_owned()),
        };
        match answer {
            Ok((word, text)) => post.say(word, text.as_bytes())?,
            Err(why) => post.decline(&why)?,
        }
    }
}

fn day_and_sums(bytes: &[u8]) -> Option<(u32, &str)> {
    let (day, sums) = str::from_utf8(bytes).ok()?.split_once('\n')?;
    Some((day.parse().ok()?, sums))
}

/// `2000 0`, then a line for each contradiction: the place of the meter, and what is kept.
fn text_of(kept: &Kept) -> String {
    let contradicted = kept.contradicted.iter().map(|Contradiction { said, kept_wh }| {
        format!("{} {} {} {kept_wh}\n", said.meter, said.quarter, said.index_wh)
    });
    format!("{} {}\n{}", kept.new, kept.known, contradicted.collect::<String>())
}

impl Kept {
    pub fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines().map(|line| {
            line.split(' ').map(|word| word.parse().ok()).collect::<Option<Vec<u64>>>()
        });
        let [new, known] = lines.next()??.try_into().ok()?;
        let contradiction = |line: Option<Vec<u64>>| {
            let [meter, quarter, index_wh, kept_wh] = line?.try_into().ok()?;
            let said = Reading { meter, quarter: quarter.try_into().ok()?, index_wh };
            Some(Contradiction { said, kept_wh })
        };
        Some(Self { new, known, contradicted: lines.map(contradiction).collect::<Option<_>>()? })
    }
}
