//! The office: reads the table of prices when somebody saves it, and gives each shop what changed.

#![allow(dead_code, reason = "a shop takes the line alone")]

use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::link::{Line, Link, LinkError, Report};
use crate::table::{LONGEST_LINE_BYTES, Numbered, Prices, read_prices};

/// Several hundred lines go in one message: with one each, a table of sixty thousand would take
/// sixty thousand calls to the network, and as many seals.
const FULL_MESSAGE_BYTES: usize = 60_000;
/// Room for one more line, and a few words.
const LARGEST_MESSAGE_BYTES: usize = FULL_MESSAGE_BYTES + LONGEST_LINE_BYTES + 100;
/// What says where a part of a message ends takes nine bytes at most.
const BYTES_AROUND_A_PART: usize = 9;
const LONGEST_SILENCE: Duration = Duration::from_secs(15);
const LONGEST_DELAY: Duration = Duration::from_secs(30);
const TIME_BETWEEN_LOOKS: Duration = Duration::from_millis(500);
/// How long a thread waits for a change before it looks whether its shop is still there.
const LONGEST_WAIT: Duration = Duration::from_secs(1);

pub fn line(report: Report) -> Line {
    let (largest_bytes, longest_silence) = (LARGEST_MESSAGE_BYTES, LONGEST_SILENCE);
    let longest_delay = LONGEST_DELAY;
    Line { purpose: "price-table 2", largest_bytes, longest_silence, longest_delay, report }
}

struct Shared {
    table: Mutex<Numbered>,
    changed: Condvar,
    /// Drawn at each start: the changes are counted from 0 again, and a shop that counted with another start gets everything.
    start: [u8; 8],
    report: Report,
}

/// Gives the prices of `file` to the shops whose key is in the folder, for ever.
pub fn serve(
    line: &Line,
    listener: &TcpListener,
    keys: &Path,
    file: &Path,
) -> Result<(), Box<dyn Error>> {
    let mut start = [0; 8];
    getrandom::fill(&mut start)?;
    let mut watched = Watched { file: file.to_owned(), seen: None, taken: None };
    let mut table = Numbered::default();
    table.take(&read_file(file)?)?;
    let shared = Arc::new(Shared {
        table: Mutex::new(table),
        changed: Condvar::new(),
        start,
        report: Arc::clone(&line.report),
    });

    let watching = Arc::clone(&shared);
    thread::spawn(move || {
        let mut told = String::new();
        loop {
            thread::sleep(TIME_BETWEEN_LOOKS);
            // It is read again at each look, and the same trouble is told once.
            let trouble = watched.look(&watching).err().map(|error| error.to_string());
            let trouble = trouble.unwrap_or_default();
            if !trouble.is_empty() && trouble != told {
                (watching.report)(format!("the shops keep the prices that they have: {trouble}"));
            }
            told = trouble;
        }
    });
    line.serve(listener, keys, move |name, link| shared.speak_to(name, link))
}

fn read_file(file: &Path) -> Result<Prices, String> {
    let text = fs::read_to_string(file).map_err(|error| match error.kind() {
        ErrorKind::InvalidData => format!("{}: save it in UTF-8", file.display()),
        _ => format!("{}: {error}", file.display()),
    })?;
    let prices = read_prices(&text).map_err(|error| format!("{}, {error}", file.display()))?;
    if prices.is_empty() {
        return Err(format!("{}: there is no price in it", file.display()));
    }
    Ok(prices)
}

/// The file, and when it was last written.
struct Watched {
    file: PathBuf,
    seen: Option<(SystemTime, u64)>,
    taken: Option<(SystemTime, u64)>,
}

impl Watched {
    /// Takes the file once it is the same at two looks: until then, somebody may be writing it.
    fn look(&mut self, office: &Shared) -> Result<(), Box<dyn Error>> {
        let state = fs::metadata(&self.file).and_then(|file| Ok((file.modified()?, file.len())));
        let state = state.ok();
        let is_quiet = state == self.seen;
        self.seen = state;
        if !is_quiet || state == self.taken {
            return Ok(());
        }
        let prices = read_file(&self.file)?;
        let mut table = office.table.lock().map_err(|_| "a thread stopped")?;
        let touched = table.take(&prices)?;
        self.taken = state;
        if touched > 0 {
            (office.report)(format!("change {}, lines touched: {touched}", table.changes));
            office.changed.notify_all();
        }
        Ok(())
    }
}

/// `price`, a name, its price, another name, its price; or `gone`, then the names that are no longer sold.
fn in_messages(lines: &[(String, Option<String>)]) -> Vec<Vec<&[u8]>> {
    let mut messages: Vec<Vec<&[u8]>> = vec![];
    let mut last_bytes = 0;
    for (name, price) in lines {
        let kind: &[u8] = if price.is_some() { b"price" } else { b"gone" };
        let parts = [Some(name), price.as_ref()].into_iter().flatten();
        let bytes: usize = parts.clone().map(|part| part.len() + BYTES_AROUND_A_PART).sum();
        last_bytes += bytes;
        let has_room = |last: &&mut Vec<&[u8]>| last[0] == kind && last_bytes <= FULL_MESSAGE_BYTES;
        if let Some(last) = messages.last_mut().filter(has_room) {
            last.extend(parts.map(String::as_bytes));
        } else {
            messages.push([kind].into_iter().chain(parts.map(String::as_bytes)).collect());
            last_bytes = bytes;
        }
    }
    messages
}

impl Shared {
    /// One shop: what it lacks, then each change.
    fn speak_to(&self, name: &str, shop: &mut Link) -> Result<(), Box<dyn Error>> {
        let known = shop.hear()?.unwrap_or_default();
        let mut has = match known.as_slice() {
            [start, changes] if *start == self.start => {
                let changes = u64::from_le_bytes(changes.as_slice().try_into()?);
                (self.report)(format!("{name} is back, and has change {changes}"));
                changes
            }
            _ => {
                shop.say(&[b"all"])?; // what it has is of another start: it begins again
                0
            }
        };
        loop {
            let (changes, lines) = {
                let table = self.wait_for_more_than(has)?;
                (table.changes, table.since(has))
            };
            if changes == has {
                shop.speaker().still_here()?;
                continue;
            }
            for message in in_messages(&lines) {
                shop.say(&message)?;
            }
            // The shop shows nothing before this: it is never between two tables.
            shop.say(&[b"so far", &self.start, &changes.to_le_bytes()])?;
            shop.hear()?.ok_or(LinkError::HungUp)?;
            (self.report)(format!("{name} has change {changes}"));
            has = changes;
        }
    }

    /// Comes back after a while even without a change.
    fn wait_for_more_than(&self, has: u64) -> Result<MutexGuard<'_, Numbered>, &'static str> {
        let table = self.table.lock().map_err(|_| "a thread stopped")?;
        let is_nothing_new = |table: &mut Numbered| table.changes == has;
        let waited = self.changed.wait_timeout_while(table, LONGEST_WAIT, is_nothing_new);
        Ok(waited.map_err(|_| "a thread stopped")?.0)
    }
}
