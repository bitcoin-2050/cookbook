//! The event recorder of a train. What happens is written as it comes, an emergency is on the disk at once, and each evening closes what
//! came since the last one in a signed page. An inquiry reads a year of them, and names the page that is damaged without stopping there.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::path::Path;

use bitcoin2050_shrincs::SecretKey;

use crate::clock::{SECONDS_IN_A_DAY, seconds_of, written, written_to_the_second};
use crate::day_book::DayBook;
use crate::signed_pages::{MOST_BODY_BYTES, Seal, each_page};
use crate::whole_lines::on_one_line;

const EMERGENCY: &str = "EMERGENCY";
const ORDINARY: &str = "ordinary";
/// An ordinary event may wait for this many others before the disk is asked to keep them.
const EVENTS_PER_SYNC: u32 = 100;
const MOST_TEXT_BYTES: usize = 1_000;
const MINUTE_LETTERS: usize = "2027-03-02 14:32".len();
const TIME_LETTERS: usize = "2027-03-02 14:32:07".len();
/// An event that waits for its page longer than this has seen an evening without a closing.
const LONGEST_WAIT_SECONDS: u64 = SECONDS_IN_A_DAY + SECONDS_IN_A_DAY / 2;
const HALF_A_PAGE_BYTES: u64 = MOST_BODY_BYTES as u64 / 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ordinary,
    /// On the disk before `note` comes back.
    Emergency,
}

impl Kind {
    pub fn of(word: &str) -> Option<Self> {
        match word {
            "ordinary" => Some(Self::Ordinary),
            "emergency" => Some(Self::Emergency),
            _ => None,
        }
    }
}

/// The recorder on board. It has no secret key: `close_day` asks for it once a day.
pub struct Recorder {
    book: DayBook,
    /// When the first event came that is in no page yet.
    waits_since_seconds: Option<u64>,
    since_sync: u32,
}

impl Recorder {
    pub fn open(folder: &Path, train: &str) -> Result<Self, String> {
        let (book, events) = DayBook::open(folder, train)?;
        let first = events.get(..MINUTE_LETTERS).and_then(|time| seconds_of(time).ok());
        Ok(Self { book, waits_since_seconds: first, since_sync: 0 })
    }

    /// What was behind the last whole line, and is not in the recorder: show it.
    pub fn half_line(&self) -> &str {
        self.book.half_line()
    }

    /// Writes what happened, at this moment. No event is refused because the evening before was not closed, or because there are too many: an emergency
    /// does not wait for somebody to close a page.
    pub fn note(&mut self, time_seconds: u64, kind: Kind, text: &str) -> Result<(), String> {
        let text = on_one_line(text).filter(|text| text.len() <= MOST_TEXT_BYTES);
        let text =
            text.ok_or_else(|| format!("an event is one line of {MOST_TEXT_BYTES} bytes at most"))?;
        let time = written_to_the_second(time_seconds);
        match kind {
            Kind::Emergency => self.book.add_and_keep(&format!("{time} {EMERGENCY} {text}"))?,
            Kind::Ordinary => self.book.add(&format!("{time} {ORDINARY} {text}"))?,
        }
        self.waits_since_seconds.get_or_insert(time_seconds);
        self.since_sync = if kind == Kind::Emergency { 0 } else { self.since_sync + 1 };
        if self.since_sync == EVENTS_PER_SYNC {
            self.book.keep()?;
            self.since_sync = 0;
        }
        Ok(())
    }

    /// What to tell the driver, or the depot: an evening went by without a closing, or half a page is full. The events are written all the same, and
    /// nothing signs them until `close_day`.
    pub fn late_close(&self, now_seconds: u64) -> Option<String> {
        let first = self.waits_since_seconds?;
        let is_late = now_seconds.saturating_sub(first) > LONGEST_WAIT_SECONDS;
        let waiting_bytes = self.waiting_bytes();
        (is_late || waiting_bytes > HALF_A_PAGE_BYTES).then(|| {
            let since = written(first);
            format!("no page was closed since {since}, and nothing signs these {waiting_bytes} bytes of events: close it now")
        })
    }

    /// The size of the events that are in no page yet.
    pub fn waiting_bytes(&self) -> u64 {
        self.book.waiting_bytes()
    }

    /// Closes what came since the last time in a signed page, and gives its seal: send it to somebody else the same evening. Nothing when nothing
    /// happened. More than a page takes makes several, and the seal is that of the last one, which stands for all of them.
    pub fn close_day(&mut self, secret_key: &SecretKey) -> Result<Option<Seal>, String> {
        let seal = self.book.close(secret_key)?;
        self.waits_since_seconds = None;
        Ok(seal)
    }
}

/// What an inquiry finds in the pages of a train.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Finding {
    pub good_pages: u64,
    pub events: u64,
    pub emergencies: u64,
    /// One line for each page that cannot be believed.
    pub faults: Vec<String>,
}

/// Reads every page with the public key of the train. `kept` is the seal that somebody received one evening: with it, an end that was cut
/// shows, and so does an old copy of the disk.
pub fn inquire(
    folder: &Path,
    train: &str,
    public_key: &[u8],
    kept: Option<&Seal>,
) -> Result<Finding, String> {
    let mut finding = Finding::default();
    let mut kept_is_here = kept.is_none();
    each_page(folder, train, public_key, |number, page| match page {
        Ok(page) => {
            let events = String::from_utf8_lossy(&page.body);
            finding.good_pages += 1;
            finding.events += events.lines().count() as u64;
            let urgent = events.lines().filter(|event| is_emergency(event));
            finding.emergencies += urgent.count() as u64;
            kept_is_here |= kept == Some(&page.seal);
        }
        Err(why) => finding.faults.push(format!("page {number}: {why}")),
    })?;
    if !kept_is_here {
        let why = "the page of the seal that you kept is not here: the end was cut, or this is an old copy";
        finding.faults.push(why.to_owned());
    }
    Ok(finding)
}

fn is_emergency(event: &str) -> bool {
    event.get(TIME_LETTERS + 1..).is_some_and(|rest| rest.starts_with(EMERGENCY))
}

/// The events of some minutes before and after a moment, `2027-03-03 14:32`, from the pages that can be believed. Then a line for each page
/// that cannot be: some of these minutes may be in it, and a silence would say that nothing happened.
pub fn around(
    folder: &Path,
    train: &str,
    public_key: &[u8],
    moment: &str,
    minutes: u64,
) -> Result<(Vec<String>, Vec<String>), String> {
    let seconds = seconds_of(moment)?;
    let margin = minutes.checked_mul(60).filter(|margin| *margin < SECONDS_IN_A_DAY);
    let margin = margin.ok_or("a day of minutes at most")?;
    // A time that is written from the year to the second sorts like the time itself.
    let first = written_to_the_second(seconds.saturating_sub(margin));
    let last = written_to_the_second(seconds + margin);
    let (mut found, mut unread) = (Vec::new(), Vec::new());
    each_page(folder, train, public_key, |number, page| {
        let page = page.map_err(|why| unread.push(format!("page {number}: {why}")));
        let body = page.map(|page| page.body).unwrap_or_default();
        let events = String::from_utf8_lossy(&body);
        let is_near = |event: &&str| {
            event.get(..TIME_LETTERS).is_some_and(|time| (first.as_str()..=&last).contains(&time))
        };
        found.extend(events.lines().filter(is_near).map(str::to_owned));
    })?;
    Ok((found, unread))
}
