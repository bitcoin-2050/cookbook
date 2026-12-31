//! The centre that watches three hundred antennas: a journal for each, each alarm once, all of them in the order in which they happened,
//! and the orders that wait for a site to call.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};
use std::fs;
use std::path::{Path, PathBuf};

use bitcoin2050_private_line::{CallError, KnownPeer};

use crate::files::{named, open_lock};
use crate::outbox::{Outbox, Waiting};
use crate::whole_lines::{Wait, WholeLines, on_one_line};

/// Both ends say it: another program with the same keys is not this one.
pub const PURPOSE: &str = "alarms of my-network v1";
pub const PIECE_BYTES: usize = 64 << 10;
const MOST_TEXT_BYTES: usize = 500;
const JOURNAL: &str = "journal";
const ORDERS: &str = "orders";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Minor,
    Major,
    Critical,
}

const SEVERITIES: [(Severity, &str); 3] =
    [(Severity::Minor, "minor"), (Severity::Major, "major"), (Severity::Critical, "critical")];

impl Severity {
    pub fn of(word: &str) -> Option<Self> {
        SEVERITIES.iter().find(|(_, name)| *name == word).map(|(severity, _)| *severity)
    }
}

impl Display for Severity {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        let word = SEVERITIES.iter().find(|(severity, _)| severity == self);
        text.write_str(word.map_or("", |(_, word)| word))
    }
}

/// What happened, and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alarm {
    /// Milliseconds since 1970. In the box, by its own clock; in the journal of the centre, by that of the centre.
    pub time_ms: u64,
    pub severity: Severity,
    pub text: String,
}

impl Alarm {
    pub fn new(time_ms: u64, severity: Severity, text: &str) -> Result<Self, String> {
        let is_kept = |text: &String| (1..=MOST_TEXT_BYTES).contains(&text.len());
        let text = on_one_line(text).filter(is_kept);
        let text =
            text.ok_or_else(|| format!("an alarm is one line of 1 to {MOST_TEXT_BYTES} bytes"))?;
        Ok(Self { time_ms, severity, text })
    }

    pub fn line(&self) -> String {
        format!("{} {} {}", self.time_ms, self.severity, self.text)
    }

    pub fn read(line: &str) -> Option<Self> {
        let mut words = line.splitn(3, ' ');
        let time_ms = words.next()?.parse().ok()?;
        let severity = Severity::of(words.next()?)?;
        Self::new(time_ms, severity, words.next()?).ok()
    }
}

/// `17 restart cell 4`.
pub fn words_of_an_order(bytes: &[u8]) -> Option<(u64, String)> {
    let (number, order) = str::from_utf8(bytes).ok()?.split_once(' ')?;
    Some((number.parse().ok()?, order.to_owned()))
}

/// An alarm, and the site that raised it.
pub type OfSite = (String, Alarm);

/// What a site did in one call.
#[derive(Debug, PartialEq, Eq)]
pub struct Heard {
    pub alarms: u64,
    /// How late the clock of the box is, in milliseconds. Below zero, it is early.
    pub clock_is_late_ms: i64,
}

pub struct Centre {
    folder: PathBuf,
}

impl Centre {
    pub fn open(folder: &Path) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        Ok(Self { folder: folder.to_owned() })
    }

    fn file(&self, site: &str, ending: &str) -> PathBuf {
        self.folder.join(format!("{site}.{ending}"))
    }

    /// Two calls with one key, or a call and somebody who writes an order, wait for each other.
    fn hold(&self, site: &str) -> Result<fs::File, String> {
        let path = self.file(site, "lock");
        let lock = open_lock(&path).and_then(|lock| lock.lock().map(|()| lock));
        lock.map_err(|error| named(&path, &error))
    }

    /// An order that waits for the next call of this site.
    pub fn order(&self, site: &str, order: &str) -> Result<u64, String> {
        if order.is_empty() || order.contains(char::is_control) {
            return Err("an order is one line".to_owned());
        }
        let _held = self.hold(site)?;
        Outbox::open(&self.file(site, ORDERS))?.add(order)
    }

    /// Whether this site has ever called. A name with a wrong letter never will.
    pub fn has_heard(&self, site: &str) -> bool {
        self.file(site, JOURNAL).exists()
    }

    /// The orders that no site has taken yet, by the name of the site.
    pub fn waiting_orders(&self) -> Result<Vec<(String, Waiting)>, String> {
        let mut waiting = Vec::new();
        for (site, path) in self.files_of(ORDERS)? {
            let orders = Outbox::open(&path)?.waiting_after(0)?;
            waiting.extend(orders.into_iter().map(|order| (site.clone(), order)));
        }
        Ok(waiting)
    }

    /// The files of the sites that end so, in the order of their names.
    fn files_of(&self, ending: &str) -> Result<Vec<(String, PathBuf)>, String> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.folder).map_err(|error| named(&self.folder, &error))? {
            let path = entry.map_err(|error| named(&self.folder, &error))?.path();
            if path.extension().is_some_and(|found| found == ending) {
                let site = path.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
                files.push((site.to_owned(), path));
            }
        }
        files.sort();
        Ok(files)
    }

    /// Answers a site. Its name comes from its key, and never from what it says.
    pub fn answer(&self, site: &mut KnownPeer, now_ms: u64) -> Result<Heard, String> {
        let name = site.person().name.clone();
        let line = |error: CallError| error.to_string();
        let _held = self.hold(&name)?;

        // 1. Its clock against ours. What the word took to come is at most `said_ago`: a fraction of a second.
        let clock = site.hear("clock").map_err(line)?;
        let clock: i64 =
            str::from_utf8(&clock).ok().and_then(|text| text.parse().ok()).ok_or("no clock")?;
        let clock_is_late_ms = i64::try_from(now_ms).map_err(|error| error.to_string())? - clock;

        // 2. The alarms that we do not have, each once.
        let mut journal = Journal::open(&self.file(&name, JOURNAL))?;
        site.say("from", journal.last_number.to_string().as_bytes()).map_err(line)?;
        let mut alarms = 0;
        loop {
            let (word, bytes) = site.hear_any().map_err(line)?;
            if word == "end" {
                break;
            }
            match journal.keep(&bytes, clock_is_late_ms) {
                Ok(count) => alarms += count,
                Err(why) => {
                    site.decline(&why).map_err(line)?;
                    return Err(why);
                }
            }
        }
        site.say("kept", journal.last_number.to_string().as_bytes()).map_err(line)?;

        // 3. What it has to do.
        let orders = Outbox::open(&self.file(&name, ORDERS))?;
        for order in orders.waiting_after(0)? {
            let text = format!("{} {}", order.number, order.text);
            site.say("order", text.as_bytes()).map_err(line)?;
            let (answer, _) = site.hear_any().map_err(line)?;
            // One that came too late stays here, and leaves again at the next call.
            if answer != "obeyed" {
                break;
            }
            orders.forget_up_to(order.number)?;
        }
        site.say("nothing more", b"").map_err(line)?;
        Ok(Heard { alarms, clock_is_late_ms })
    }

    /// Every alarm of every site, in the order in which they happened, by the clock of the centre. Then the lines that cannot be read: a
    /// disk that lost one must not look like a quiet site.
    pub fn in_order(&self) -> Result<(Vec<OfSite>, Vec<String>), String> {
        let (mut all, mut unread) = (Vec::new(), Vec::new());
        for (site, path) in self.files_of(JOURNAL)? {
            let text = fs::read_to_string(&path).map_err(|error| named(&path, &error))?;
            for (number, line) in (1..).zip(text.lines()) {
                match line.split_once(' ').and_then(|(_, alarm)| Alarm::read(alarm)) {
                    Some(alarm) => all.push((site.clone(), alarm)),
                    None => unread.push(format!("{site}: line {number} cannot be read")),
                }
            }
        }
        all.sort_by_key(|(_, alarm)| alarm.time_ms);
        Ok((all, unread))
    }
}

/// The alarms of one site, as the centre keeps them.
struct Journal {
    lines: WholeLines,
    last_number: u64,
}

impl Journal {
    fn open(path: &Path) -> Result<Self, String> {
        let (lines, text) = WholeLines::open(path)?;
        let last = text.lines().last();
        let last_number = last.map_or(Some(0), |line| line.split_once(' ')?.0.parse().ok());
        let last_number = last_number.ok_or_else(|| named(path, &"its last line has no number"))?;
        Ok(Self { lines, last_number })
    }

    /// Keeps the lines that are new, with their hour by our clock. A gap is refused, and nothing of the piece is kept.
    fn keep(&mut self, piece: &[u8], clock_is_late_ms: i64) -> Result<u64, String> {
        let text = str::from_utf8(piece).map_err(|_| "these alarms are no text")?;
        let (mut lines, mut next) = (String::new(), self.last_number + 1);
        for line in text.lines() {
            let read = line.split_once(' ').and_then(|(number, alarm)| {
                Some((number.parse::<u64>().ok()?, Alarm::read(alarm)?))
            });
            let (number, mut alarm) = read.ok_or("a line is no alarm")?;
            if number < next {
                continue;
            }
            if number != next {
                return Err(format!("alarm {next} is missing: {number} came in its place"));
            }
            alarm.time_ms = alarm.time_ms.saturating_add_signed(clock_is_late_ms);
            lines = format!("{lines}{number} {}\n", alarm.line());
            next += 1;
        }
        self.lines.add(&lines, Wait::ForTheDisk)?;
        let kept = next - 1 - self.last_number;
        self.last_number = next - 1;
        Ok(kept)
    }
}
