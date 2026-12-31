//! The temperatures of a truck, in a signed page for each hour, and who is right when a pallet is refused.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, HashSet};
use std::fmt::{self, Display};
use std::path::{Path, PathBuf};

use bitcoin2050_shrincs::SecretKey;

use crate::clock::{seconds_of, written};
use crate::signed_pages::{Binder, Seal, each_page, read_page};

const SECONDS_IN_AN_HOUR: u64 = 3_600;
const SECONDS_IN_A_MINUTE: u64 = 60;
/// A probe that says nothing for longer than this is told: nobody knows what happened meanwhile.
const LONGEST_SILENCE_MINUTES: u64 = 5;
/// What a probe can measure in a truck. The usual ones say 85 before their first measure, and -127 once their cable is cut.
const COLDEST: Celsius = Celsius(-6_000);
const WARMEST: Celsius = Celsius(6_000);
const HUNDREDTHS: i32 = 100;

/// Hundredths of a degree: no rounding between the page and whoever reads it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Celsius(pub i32);

impl Celsius {
    /// `-18.42`, `-18.4` or `-18`. An empty cell is no measure, and never a zero.
    pub fn read(text: &str) -> Result<Self, String> {
        let refused = || format!("{text:?}: a temperature is written -18.42");
        let (is_negative, digits) = match text.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, text),
        };
        let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
        let is_number = |digits: &str, most: usize| {
            (1..=most).contains(&digits.len()) && digits.bytes().all(|digit| digit.is_ascii_digit())
        };
        if !is_number(whole, 3) || !is_number(part, 2) {
            return Err(refused());
        }
        let whole: i32 = whole.parse().map_err(|_| refused())?;
        let hundredths: i32 = format!("{part:0<2}").parse().map_err(|_| refused())?;
        let size = whole * HUNDREDTHS + hundredths;
        let celsius = Self(if is_negative { -size } else { size });
        if !(COLDEST..=WARMEST).contains(&celsius) {
            return Err(format!("{text}: no truck is at this temperature, look at the probe"));
        }
        Ok(celsius)
    }
}

impl Display for Celsius {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let size = self.0.abs();
        write!(text, "{sign}{}.{:02}", size / HUNDREDTHS, size % HUNDREDTHS)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measure {
    pub time_seconds: u64,
    pub probe: String,
    pub celsius: Celsius,
}

impl Measure {
    /// `2027-06-12 14:05,probe-3,-18.42`.
    pub fn read(line: &str) -> Result<Self, String> {
        let cells: Vec<&str> = line.split(',').collect();
        let [time, probe, celsius] = cells[..] else {
            return Err(format!("{line:?}: a measure is a time, a probe and a temperature"));
        };
        if probe.is_empty() || probe.contains(char::is_control) {
            return Err(format!("{probe:?}: this is no name of a probe"));
        }
        Ok(Self {
            time_seconds: seconds_of(time)?,
            probe: probe.to_owned(),
            celsius: Celsius::read(celsius)?,
        })
    }

    fn line(&self) -> String {
        format!("{},{},{}\n", written(self.time_seconds), self.probe, self.celsius)
    }

    fn hour(&self) -> u64 {
        self.time_seconds / SECONDS_IN_AN_HOUR
    }
}

const NO_LAST_END: &str = "the last line has no end: the file is cut, or still being written. When it is whole, end it with a new line";

/// Every measure of a file, or the first line that is none. The last line has its end: a number that has lost its last digit is a number too.
pub fn read_measures(text: &str) -> Result<Vec<Measure>, String> {
    let lines = (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty());
    let read = |(number, line): (u32, &str)| {
        Measure::read(line.trim_end()).map_err(|why| format!("line {number}: {why}"))
    };
    let measures = lines.map(read).collect::<Result<_, _>>()?;
    if text.is_empty() || text.ends_with('\n') { Ok(measures) } else { Err(NO_LAST_END.to_owned()) }
}

/// The box in the truck.
pub struct Logger {
    folder: PathBuf,
    truck: String,
    public_key: Vec<u8>,
    binder: Binder,
    /// The time of the last measure that is signed. Nothing older comes in after it.
    last_seconds: Option<u64>,
}

impl Logger {
    pub fn open(folder: &Path, truck: &str, public_key: &[u8]) -> Result<Self, String> {
        let binder = Binder::open(folder, truck)?;
        // The last page that can be believed: a damaged one does not stop the box.
        let pages = (1..=binder.count()).rev();
        let last = pages.flat_map(|number| read_page(folder, number, truck, public_key)).next();
        let last = last.and_then(|page| {
            let body = String::from_utf8_lossy(&page.body).into_owned();
            Measure::read(body.lines().last()?).ok()
        });
        Ok(Self {
            folder: folder.to_owned(),
            truck: truck.to_owned(),
            public_key: public_key.to_vec(),
            binder,
            last_seconds: last.map(|measure| measure.time_seconds),
        })
    }

    /// These measures without those that are signed already, line for line: a file that a power cut stopped after two of its hours is given again whole.
    pub fn not_signed_yet(&self, measures: Vec<Measure>) -> Vec<Measure> {
        let Some(first) = measures.iter().map(|measure| measure.time_seconds).min() else {
            return measures;
        };
        let mut signed = HashSet::new();
        for number in (1..=self.binder.count()).rev() {
            // What a damaged page held is not known: its measures are refused, as any that is older than the last one.
            let page = read_page(&self.folder, number, &self.truck, &self.public_key);
            let Ok(page) = page else { continue };
            let lines = String::from_utf8_lossy(&page.body).into_owned();
            let last = lines.lines().last().and_then(|line| Measure::read(line).ok());
            if last.is_some_and(|last| last.time_seconds < first) {
                break;
            }
            signed.extend(lines.lines().map(|line| format!("{line}\n")));
        }
        measures.into_iter().filter(|measure| !signed.contains(&measure.line())).collect()
    }

    /// Signs a page for each hour of these measures, and gives how many. Nothing is written when one of them is older than what is signed.
    pub fn record(&mut self, measures: &[Measure], key: &SecretKey) -> Result<usize, String> {
        let mut measures: Vec<&Measure> = measures.iter().collect();
        measures.sort_by_key(|measure| measure.time_seconds);
        let first = measures.first().map(|measure| measure.time_seconds);
        if let Some((first, last)) =
            first.zip(self.last_seconds).filter(|(first, last)| first <= last)
        {
            let [first, last] = [first, last].map(written);
            return Err(format!("a measure of {first} comes after that of {last}, already signed"));
        }
        let mut pages = 0;
        for hour in measures.chunk_by(|one, next| one.hour() == next.hour()) {
            let body: String = hour.iter().map(|measure| measure.line()).collect();
            self.binder.add(body.as_bytes(), key)?;
            self.last_seconds = hour.last().map(|measure| measure.time_seconds);
            pages += 1;
        }
        Ok(pages)
    }
}

/// What the two parties agreed on: nothing above `limit` for more than `minutes`.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub limit: Celsius,
    pub minutes: u64,
}

/// Some time during which a probe was too warm, or said nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub probe: String,
    pub from_seconds: u64,
    pub to_seconds: u64,
    /// The highest temperature, or nothing when the probe was silent.
    pub highest: Option<Celsius>,
}

impl Stretch {
    pub fn minutes(&self) -> u64 {
        (self.to_seconds - self.from_seconds) / SECONDS_IN_A_MINUTE
    }
}

#[derive(Debug, Default)]
pub struct Verdict {
    pub measures: u64,
    pub first_seconds: Option<u64>,
    pub last_seconds: Option<u64>,
    pub too_warm: Vec<Stretch>,
    pub silent: Vec<Stretch>,
    /// The pages that cannot be believed.
    pub faults: Vec<String>,
}

/// Judges a journey with the public key of the truck and the seal that the client received with the goods. What was signed after that seal
/// says nothing of this delivery, and is not read.
pub fn judge(
    folder: &Path,
    truck: &str,
    public_key: &[u8],
    rule: Rule,
    delivery: &Seal,
) -> Result<Verdict, String> {
    let mut verdict = Verdict::default();
    let mut probes: BTreeMap<String, Follower> = BTreeMap::new();
    let mut is_delivered = false;
    each_page(folder, truck, public_key, |number, page| {
        if is_delivered {
            return;
        }
        let read = page.and_then(|page| {
            is_delivered = page.seal == *delivery;
            read_measures(&String::from_utf8_lossy(&page.body))
        });
        let measures = read.unwrap_or_else(|why| {
            verdict.faults.push(format!("page {number}: {why}"));
            Vec::new()
        });
        for measure in measures {
            verdict.measures += 1;
            let start = *verdict.first_seconds.get_or_insert(measure.time_seconds);
            verdict.last_seconds = Some(measure.time_seconds);
            let follower =
                probes.entry(measure.probe.clone()).or_insert_with(|| Follower::from(start));
            follower.see(&measure, rule, &mut verdict);
        }
    })?;
    if !is_delivered {
        let why = "the seal of the delivery is not here: these pages were written again, or cut";
        verdict.faults.push(why.to_owned());
    }
    for (probe, follower) in probes {
        follower.end(&probe, rule, &mut verdict);
    }
    verdict.too_warm.sort_by_key(|stretch| stretch.from_seconds);
    verdict.silent.sort_by_key(|stretch| stretch.from_seconds);
    Ok(verdict)
}

/// One probe, from a measure to the next, across the hours and the days. It must speak from the start of the journey to its end: one that somebody
/// unplugged on the way says nothing of what melted after it.
struct Follower {
    last_seconds: u64,
    warm: Option<Stretch>,
}

impl Follower {
    fn from(start_of_the_journey: u64) -> Self {
        Self { last_seconds: start_of_the_journey, warm: None }
    }

    /// The time since its last word, when it is too long, goes in the verdict.
    fn speaks_at(&mut self, probe: &str, now: u64, verdict: &mut Verdict) {
        let silence_seconds = now.saturating_sub(self.last_seconds);
        if silence_seconds > LONGEST_SILENCE_MINUTES * SECONDS_IN_A_MINUTE {
            verdict.silent.push(Stretch {
                probe: probe.to_owned(),
                from_seconds: self.last_seconds,
                to_seconds: now,
                highest: None,
            });
        }
        self.last_seconds = now;
    }

    fn see(&mut self, measure: &Measure, rule: Rule, verdict: &mut Verdict) {
        let now = measure.time_seconds;
        self.speaks_at(&measure.probe, now, verdict);
        if let Some(warm) = &mut self.warm {
            // Until the first measure that is cold again: a door closed at 14:46 is seen at 14:47.
            warm.to_seconds = now;
        }
        if measure.celsius > rule.limit {
            let warm = self.warm.get_or_insert_with(|| Stretch {
                probe: measure.probe.clone(),
                from_seconds: now,
                to_seconds: now,
                highest: None,
            });
            warm.highest = warm.highest.max(Some(measure.celsius));
        } else {
            self.close(rule, verdict);
        }
    }

    fn close(&mut self, rule: Rule, verdict: &mut Verdict) {
        verdict.too_warm.extend(self.warm.take().filter(|warm| warm.minutes() > rule.minutes));
    }

    /// The goods are delivered with the last measure of the journey, whichever probe took it.
    fn end(mut self, probe: &str, rule: Rule, verdict: &mut Verdict) {
        self.close(rule, verdict);
        if let Some(delivery) = verdict.last_seconds {
            self.speaks_at(probe, delivery, verdict);
        }
    }
}
