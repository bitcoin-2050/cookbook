//! The watch: which machines are sound, which have changed, which run an old release, and which say nothing any more.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fmt::{self, Display};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_private_line::KnownPeer;
use bitcoin2050_shrincs::SecretKey;

use crate::clock::{written, written_day};
use crate::day_book::DayBook;
use crate::files::{Readers, named, replace};
use crate::machine::Report;
use crate::signed_pages::{Seal, begin_with_key, each_page};

/// The machines report once a day: two hours more, and one that says nothing is told.
const LONGEST_SILENCE_SECONDS: u64 = 26 * 3_600;
/// A report that took longer to come was kept by somebody on the way.
const OLDEST_REPORT: Duration = Duration::from_secs(60);
/// How long a report waits while another program closes the day.
const PATIENCE: Duration = Duration::from_secs(10);
/// The name on the signed pages of the journal.
pub const OWNER: &str = "watch";
/// The folder of these pages, in that of the watch.
pub const JOURNAL: &str = "journal";
const LAST: &str = "last";
const PUBLIC_KEY: &str = "public";

pub struct Watch {
    folder: PathBuf,
}

/// What the watch thinks of a machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Sound,
    /// Something is no longer as it was signed.
    Changed(Vec<String>),
    /// It is whole, and a newer release is out: somebody may be hiding it from this machine.
    Old {
        version: u32,
    },
    /// Its release is over since this day.
    Over {
        good_until: String,
    },
    Silent {
        since: Option<u64>,
    },
}

impl Display for State {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sound => write!(text, "sound"),
            Self::Changed(faults) => write!(text, "NOT SOUND: {}", faults.join("; ")),
            Self::Old { version } => write!(text, "OLD: it has release {version}"),
            Self::Over { good_until } => {
                write!(text, "OVER: its release was good until {good_until}")
            }
            Self::Silent { since: Some(since) } => write!(text, "SILENT since {}", written(*since)),
            Self::Silent { since: None } => write!(text, "SILENT: it never reported"),
        }
    }
}

impl Watch {
    pub fn open(folder: &Path) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        Ok(Self { folder: folder.to_owned() })
    }

    /// Hears a machine. Its name comes from its key: nobody reports for another one.
    pub fn hear(&self, machine: &mut KnownPeer, now_seconds: u64) -> Result<Report, String> {
        let name = machine.person().name.clone();
        let text = machine.hear("report").map_err(|error| error.to_string())?;
        if machine.said_ago() > OLDEST_REPORT {
            machine.decline("this was said too long ago").map_err(|error| error.to_string())?;
            return Err(format!("{name}: a report that was held on the way"));
        }
        let report = Report::read(&String::from_utf8_lossy(&text)).ok_or("this is no report")?;
        self.keep(&name, &report, now_seconds)?;
        machine.say("written", b"").map_err(|error| error.to_string())?;
        Ok(report)
    }

    /// In the journal first: a report that nobody can take away, then the last word of this machine.
    fn keep(&self, name: &str, report: &Report, now_seconds: u64) -> Result<(), String> {
        let line = report.text().trim_end().replace('\n', "; ");
        let mut book = self.book()?;
        book.add_and_keep(&format!("{} {name} {line}", written(now_seconds)))?;
        let path = self.folder.join(format!("{name}.{LAST}"));
        let last = format!("{now_seconds}\n{}", report.text());
        replace(&path, Readers::OwnerOnly, last.as_bytes()).map_err(|error| named(&path, &error))
    }

    /// The journal, once no other program has it.
    fn book(&self) -> Result<DayBook, String> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            match DayBook::open(&self.folder.join(JOURNAL), OWNER) {
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
                opened => return opened.map(|(book, _)| book),
            }
        }
    }

    /// Before the first evening: no other key closes the journal.
    pub fn begin(&self, public_key: &[u8]) -> Result<(), String> {
        begin_with_key(&self.folder.join(JOURNAL), public_key)
    }

    /// Closes the day of the journal in a signed page, and gives its seal.
    pub fn close_day(&self, key: &SecretKey) -> Result<Option<Seal>, String> {
        self.book()?.close(key)
    }

    /// Every report of the pages that can be believed, a line for each, then why the other pages cannot be. `kept` is the seal that somebody received one
    /// evening: with it, an end that was cut shows.
    pub fn journal(
        &self,
        public_key: &[u8],
        kept: Option<&Seal>,
    ) -> Result<(String, Vec<String>), String> {
        let folder = self.folder.join(JOURNAL);
        let (mut reports, mut faults) = (String::new(), Vec::new());
        let mut kept_is_here = kept.is_none();
        each_page(&folder, OWNER, public_key, |number, page| match page {
            Ok(page) => {
                reports += &String::from_utf8_lossy(&page.body);
                kept_is_here |= kept == Some(&page.seal);
            }
            Err(why) => faults.push(format!("page {number}: {why}")),
        })?;
        if !kept_is_here {
            let why = "the page of the seal that you kept is not here: the end was cut, or this is an old copy";
            faults.push(why.to_owned());
        }
        if reports.is_empty() && faults.is_empty() {
            return Err(named(&folder, &"no evening is closed here yet"));
        }
        Ok((reports, faults))
    }

    /// Every machine of the folder of keys, those that never called too. `last_release` is what they should run.
    pub fn look(
        &self,
        machines: &Path,
        last_release: u32,
        now_seconds: u64,
    ) -> Result<BTreeMap<String, State>, String> {
        let mut states = BTreeMap::new();
        for entry in fs::read_dir(machines).map_err(|error| named(machines, &error))? {
            let path = entry.map_err(|error| named(machines, &error))?.path();
            let name = path.file_stem().and_then(|name| name.to_str()).map(str::to_owned);
            let name = name.filter(|_| path.extension().is_some_and(|end| end == PUBLIC_KEY));
            if let Some(name) = name {
                let state = self.state_of(&name, last_release, now_seconds)?;
                states.insert(name, state);
            }
        }
        Ok(states)
    }

    fn state_of(&self, name: &str, last_release: u32, now_seconds: u64) -> Result<State, String> {
        let path = self.folder.join(format!("{name}.{LAST}"));
        if !path.exists() {
            return Ok(State::Silent { since: None });
        }
        let text = fs::read_to_string(&path).map_err(|error| named(&path, &error))?;
        let read = || -> Option<(u64, Report)> {
            let (since, report) = text.split_once('\n')?;
            Some((since.parse().ok()?, Report::read(report)?))
        };
        let (since, report) = read().ok_or_else(|| named(&path, &"this file is damaged"))?;
        // Silence comes first: a machine that was sound last week may be anything today.
        if now_seconds.saturating_sub(since) > LONGEST_SILENCE_SECONDS {
            return Ok(State::Silent { since: Some(since) });
        }
        Ok(match report {
            Report { faults, .. } if !faults.is_empty() => State::Changed(faults),
            Report { version: Some(version), good_until: Some(good_until), .. } => {
                if version < last_release {
                    State::Old { version }
                } else if good_until < written_day(now_seconds) {
                    State::Over { good_until }
                } else {
                    State::Sound
                }
            }
            _ => State::Changed(vec!["its release is unknown".to_owned()]),
        })
    }
}
