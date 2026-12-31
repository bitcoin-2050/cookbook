//! The register of a test bench at the end of a line. The limits are in it with the measures, every try of a part has its line, and each shift is
//! closed in a signed page: whoever receives the parts reads what each one measured, how many times it was tried, and with which limits.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use bitcoin2050_shrincs::SecretKey;

use crate::clock::written_to_the_second;
use crate::day_book::DayBook;
use crate::signed_pages::{Page, Seal, each_page};

const LIMITS_TITLES: &str = "measure,low,high";
/// The first word of a line of the register, after its time.
const LIMITS: &str = "limits";
const TEST: &str = "test";
const TIME_LETTERS: usize = "2027-03-02 14:32:07".len();
const MOST_NAME_BYTES: usize = 100;
const NOT_OURS: &str = "it is signed, and a line of it is not one of a test bench";

/// A number with the digits that somebody wrote: `2.0` is shown as `2.0`.
#[derive(Debug, Clone, PartialEq)]
pub struct Value {
    text: String,
    number: f64,
}

impl Value {
    pub fn read(text: &str) -> Result<Self, String> {
        let is_plain = text.bytes().all(|letter| matches!(letter, b'0'..=b'9' | b'.' | b'-'));
        let number = text.parse().ok().filter(|number: &f64| is_plain && number.is_finite());
        let number = number.ok_or_else(|| format!("`{text}`: a number is written 1.4"))?;
        Ok(Self { text: text.to_owned(), number })
    }
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

/// Between which values a part is good, for each measure. Both ends are good.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits(BTreeMap<String, (Value, Value)>);

impl Limits {
    /// Reads `pressure_bar,180,220` under its titles, a line for each measure.
    pub fn read_table(table: &str) -> Result<Self, String> {
        let table = table.strip_prefix('\u{feff}').unwrap_or(table);
        let mut lines =
            (1..).zip(table.lines().map(str::trim)).filter(|(_, line)| !line.is_empty());
        if lines.next().is_none_or(|(_, titles)| titles != LIMITS_TITLES) {
            return Err(format!("line 1: `{LIMITS_TITLES}` is expected"));
        }
        let mut limits = BTreeMap::new();
        for (number, line) in lines {
            let at_line = |why: String| format!("line {number}: {why}");
            let cells: Vec<&str> = line.split(',').map(str::trim).collect();
            let [measure, low, high] = cells[..] else {
                return Err(at_line(format!("`{LIMITS_TITLES}` is expected")));
            };
            let between = between(low, high).map_err(at_line)?;
            if limits.insert(name(measure).map_err(at_line)?, between).is_some() {
                return Err(at_line(format!("{measure} is there twice")));
            }
        }
        if limits.is_empty() {
            return Err("line 2: there is no measure".to_owned());
        }
        Ok(Self(limits))
    }

    /// `leak_ml_min=0..2.0 pressure_bar=180..220`.
    fn read_line(words: &str) -> Option<Self> {
        let read = |word: &str| {
            let (measure, limits) = word.split_once('=')?;
            let (low, high) = limits.split_once("..")?;
            Some((name(measure).ok()?, between(low, high).ok()?))
        };
        words.split(' ').map(read).collect::<Option<_>>().map(Self)
    }

    /// A part has every measure of the limits, and no other: one that a station forgets to send would make a part good.
    fn judge(&self, measures: &Measures) -> Result<Vec<String>, String> {
        if let Some(unknown) = measures.0.keys().find(|measure| !self.0.contains_key(*measure)) {
            return Err(format!("{unknown}: there is no limit for this measure"));
        }
        let mut faults = Vec::new();
        for (measure, (low, high)) in &self.0 {
            let value = measures.0.get(measure).ok_or_else(|| format!("{measure} is missing"))?;
            if !(low.number..=high.number).contains(&value.number) {
                faults.push(format!("{measure} {value} is not in {low}..{high}"));
            }
        }
        Ok(faults)
    }
}

impl fmt::Display for Limits {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words = self.0.iter().map(|(measure, (low, high))| format!("{measure}={low}..{high}"));
        formatter.write_str(&words.collect::<Vec<_>>().join(" "))
    }
}

fn between(low: &str, high: &str) -> Result<(Value, Value), String> {
    let (low, high) = (Value::read(low)?, Value::read(high)?);
    if low.number > high.number {
        return Err(format!("no part is between {low} and {high}"));
    }
    Ok((low, high))
}

/// The number of a part, or the name of a measure: one word, so that nobody writes a line of the register inside it.
fn name(word: &str) -> Result<String, String> {
    let is_one_word = !word.contains(|letter: char| {
        letter.is_whitespace() || letter.is_control() || matches!(letter, '=' | ',')
    });
    if word.is_empty() || word.len() > MOST_NAME_BYTES || !is_one_word {
        return Err(format!("{word:?}: a name is one word, without `=` or a comma"));
    }
    Ok(word.to_owned())
}

/// What the bench measured on a part.
#[derive(Debug, Clone, PartialEq)]
pub struct Measures(BTreeMap<String, Value>);

impl Measures {
    /// `leak_ml_min=1.4`, a word for each measure.
    pub fn read<'words>(words: impl IntoIterator<Item = &'words str>) -> Result<Self, String> {
        let mut measures = BTreeMap::new();
        for word in words {
            let cells = word.split_once('=');
            let (measure, value) = cells.ok_or_else(|| {
                format!("`{word}`: a measure is written leak_ml_min=1.4, without a space")
            })?;
            if measures.insert(name(measure)?, Value::read(value)?).is_some() {
                return Err(format!("{measure} is there twice"));
            }
        }
        Ok(Self(measures))
    }
}

impl fmt::Display for Measures {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words = self.0.iter().map(|(measure, value)| format!("{measure}={value}"));
        formatter.write_str(&words.collect::<Vec<_>>().join(" "))
    }
}

/// The bench. It has no secret key: `close_shift` asks for it.
pub struct Bench {
    book: DayBook,
    limits: Option<Limits>,
}

impl Bench {
    pub fn open(folder: &Path, bench: &str) -> Result<Self, String> {
        let (book, lines) = DayBook::open(folder, bench)?;
        let limits = lines.lines().rev().find_map(|line| match Entry::read(line)?.said {
            Said::Limits(limits) => Some(limits),
            Said::Test(..) => None,
        });
        Ok(Self { book, limits })
    }

    /// What was behind the last whole line, and is not in the register: show it.
    pub fn half_line(&self) -> &str {
        self.book.half_line()
    }

    /// Puts limits in force, from this line on. They are said again in each shift: its page is then read without the others.
    pub fn set_limits(&mut self, time_seconds: u64, limits: Limits) -> Result<(), String> {
        self.write(time_seconds, &format!("{LIMITS} {limits}"))?;
        self.limits = Some(limits);
        Ok(())
    }

    /// Writes a try of a part, good or bad, and says what is out of the limits: nothing for a good one. The line is on the disk before you know:
    /// nobody opens the clamp on a bad part and forgets it. After an error the try is not in the register: do it again.
    pub fn record(
        &mut self,
        time_seconds: u64,
        part: &str,
        measures: &Measures,
    ) -> Result<Vec<String>, String> {
        let limits = self.limits.as_ref().ok_or("no limits in this shift yet: say them first")?;
        let faults = limits.judge(measures)?;
        self.write(time_seconds, &format!("{TEST} {} {measures}", name(part)?))?;
        Ok(faults)
    }

    fn write(&mut self, time_seconds: u64, said: &str) -> Result<(), String> {
        self.book.add_and_keep(&format!("{} {said}", written_to_the_second(time_seconds)))
    }

    /// Closes the shift in a signed page, and gives its seal: send it to whoever receives the parts, the same evening.
    pub fn close_shift(&mut self, secret_key: &SecretKey) -> Result<Option<Seal>, String> {
        self.limits = None;
        self.book.close(secret_key)
    }
}

/// A line of the register.
struct Entry<'line> {
    time: &'line str,
    said: Said<'line>,
}

enum Said<'line> {
    Limits(Limits),
    Test(&'line str, Measures),
}

impl<'line> Entry<'line> {
    fn read(line: &'line str) -> Option<Self> {
        let (time, said) = line.split_at_checked(TIME_LETTERS)?;
        let (kind, rest) = said.strip_prefix(' ')?.split_once(' ')?;
        let said = match kind {
            LIMITS => Said::Limits(Limits::read_line(rest)?),
            TEST => {
                let (part, measures) = rest.split_once(' ')?;
                Said::Test(part, Measures::read(measures.split(' ')).ok()?)
            }
            _ => return None,
        };
        Some(Self { time, said })
    }
}

/// One time that a part was on the bench.
#[derive(Debug, Clone, PartialEq)]
pub struct Try {
    pub part: String,
    pub time: String,
    pub page: u64,
    pub measures: Measures,
    /// The limits that were in force.
    pub limits: Limits,
    /// What was out of them.
    pub faults: Vec<String>,
}

impl Try {
    pub fn is_good(&self) -> bool {
        self.faults.is_empty()
    }
}

/// What somebody finds in the whole register, with the public key of the bench alone.
#[derive(Debug, Default, PartialEq)]
pub struct Finding {
    pub good_pages: u64,
    pub tries: Vec<Try>,
    /// When the limits became others, and what they were from then on.
    pub changes: Vec<(String, Limits)>,
    /// One line for each page that cannot be believed. A part may have been tried there.
    pub faults: Vec<String>,
}

impl Finding {
    /// Reads every page. `kept` is the seal that you received one evening: with it, an end that was cut shows, and so does a register that the
    /// owner of the bench wrote again.
    pub fn read(
        folder: &Path,
        bench: &str,
        public_key: &[u8],
        kept: Option<&Seal>,
    ) -> Result<Self, String> {
        let mut finding = Self::default();
        let mut kept_is_here = kept.is_none();
        each_page(folder, bench, public_key, |number, page| {
            let taken = page.and_then(|page| {
                kept_is_here |= kept == Some(&page.seal);
                finding.take(&page)
            });
            match taken {
                Ok(()) => finding.good_pages += 1,
                Err(why) => finding.faults.push(format!("page {number}: {why}")),
            }
        })?;
        if !kept_is_here {
            let why = "no page has the seal that you kept: the end was cut, or the register was written again";
            finding.faults.push(why.to_owned());
        }
        Ok(finding)
    }

    /// Judges each try of a page again, with the limits that were in force.
    fn take(&mut self, page: &Page) -> Result<(), String> {
        let text = str::from_utf8(&page.body).map_err(|_| NOT_OURS)?;
        let (mut tries, mut changes) = (Vec::new(), Vec::new());
        let mut limits: Option<Limits> = None;
        let mut before = self.changes.last().map(|(_, limits)| limits.clone());
        for line in text.lines() {
            let Entry { time, said } = Entry::read(line).ok_or(NOT_OURS)?;
            match said {
                Said::Limits(said) => {
                    if before.as_ref() != Some(&said) {
                        changes.push((time.to_owned(), said.clone()));
                    }
                    before = Some(said.clone());
                    limits = Some(said);
                }
                Said::Test(part, measures) => {
                    let limits = limits.clone().ok_or(NOT_OURS)?;
                    let faults = limits.judge(&measures).map_err(|_| NOT_OURS)?;
                    let (part, time) = (part.to_owned(), time.to_owned());
                    tries.push(Try { part, time, page: page.number, measures, limits, faults });
                }
            }
        }
        self.tries.append(&mut tries);
        self.changes.append(&mut changes);
        Ok(())
    }

    /// Every time that this part was on the bench, the first one first.
    pub fn tries_of(&self, part: &str) -> Vec<&Try> {
        self.tries.iter().filter(|one| one.part == part).collect()
    }

    /// The parts by how they ended: good at once, good after several tries with their number, and never good.
    pub fn parts(&self) -> Parts {
        let mut tries: BTreeMap<&str, (usize, bool)> = BTreeMap::new();
        for one in &self.tries {
            let (count, is_good) = tries.entry(&one.part).or_default();
            *count += 1;
            *is_good = one.is_good(); // the last word is that of the last try
        }
        let mut parts = Parts::default();
        for (part, (count, is_good)) in tries {
            match (is_good, count) {
                (true, 1) => parts.good_at_once += 1,
                (true, _) => _ = parts.good_in_the_end.insert(part.to_owned(), count),
                (false, _) => _ = parts.bad.insert(part.to_owned()),
            }
        }
        parts
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub good_at_once: usize,
    /// With the number of tries that it took.
    pub good_in_the_end: BTreeMap<String, usize>,
    pub bad: BTreeSet<String>,
}

impl Parts {
    pub fn count(&self) -> usize {
        self.good_at_once + self.good_in_the_end.len() + self.bad.len()
    }
}
