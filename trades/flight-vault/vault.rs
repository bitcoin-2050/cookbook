//! The flights of an airline, kept until long after the aircraft are gone. Ten minutes of one of them leave with their proof: whoever has the
//! public key of the airline checks them without the vault.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::Write as _;
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::hex;
use bitcoin2050_shrincs::SecretKey;

use crate::batch::{MerkleRoot, Proof, Sealed};
use crate::clock::{seconds_of, written};
use crate::files::{Readers, named, read_small, replace, write_new};
use crate::recording::{Recording, SECONDS_IN_A_MINUTE, open_piece};
use crate::signed_pages::{Binder, Page, Seal, each_page, page_file, read_page};

const EXTRACT_TITLE: &str = "minutes of a flight, version 1";
const MOST_FLIGHT_BYTES: usize = 1 << 30;
const MOST_PAGE_BYTES: usize = 1 << 20;
const FIELDS: [&str; 6] = ["flight ", "start ", "columns ", "seconds ", "line ", "sizes "];

/// What the page of a flight says. It leaves whole with any minute of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flight {
    /// `aircraft-12_flight-1047`.
    pub name: String,
    pub start_seconds: u64,
    pub columns: Vec<String>,
    pub seconds: usize,
    /// One line for all the minutes: change a number of one, and it is another line.
    line: MerkleRoot,
    /// The bytes of each minute, one after the other in the file of the flight.
    sizes: Vec<usize>,
}

impl Flight {
    fn text(&self) -> String {
        let sizes: Vec<String> = self.sizes.iter().map(usize::to_string).collect();
        let values = [
            self.name.clone(),
            written(self.start_seconds),
            self.columns.join(","),
            self.seconds.to_string(),
            self.line.to_string(),
            sizes.join(","),
        ];
        FIELDS.iter().zip(values).map(|(field, value)| format!("{field}{value}\n")).collect()
    }

    fn read(page: &Page) -> Result<Self, String> {
        let text = String::from_utf8_lossy(&page.body);
        let mut lines = text.lines();
        let mut values = FIELDS.iter().map(|field| lines.next()?.strip_prefix(field));
        let mut value = || values.next().flatten();
        let read = (|| {
            Some(Self {
                name: value()?.to_owned(),
                start_seconds: seconds_of(value()?).ok()?,
                columns: value()?.split(',').map(str::to_owned).collect(),
                seconds: value()?.parse().ok()?,
                line: value()?.parse().ok()?,
                sizes: value()?.split(',').map(|size| size.parse().ok()).collect::<Option<_>>()?,
            })
        })();
        let flight = read.ok_or_else(|| "this page is no flight".to_owned())?;
        let is_whole = flight.seconds.div_ceil(SECONDS_IN_A_MINUTE) == flight.sizes.len();
        if is_whole { Ok(flight) } else { Err("this page is no flight".to_owned()) }
    }

    /// Where a minute is in the file of the flight.
    fn place_of(&self, minute: usize) -> Range<usize> {
        let start = self.sizes[..minute].iter().sum();
        start..start + self.sizes[minute]
    }

    /// The last minute of a flight is seldom a whole one.
    fn seconds_in(&self, minute: usize) -> usize {
        (self.seconds - minute * SECONDS_IN_A_MINUTE).min(SECONDS_IN_A_MINUTE)
    }

    fn place_in_words(&self, minute: usize) -> String {
        format!("{} of {}", minute + 1, self.sizes.len())
    }
}

pub struct Vault {
    folder: PathBuf,
    airline: String,
}

impl Vault {
    pub fn at(folder: &Path, airline: &str) -> Self {
        Self { folder: folder.to_owned(), airline: airline.to_owned() }
    }

    fn file(&self, page: u64, ending: &str) -> PathBuf {
        self.folder.join(format!("{page:06}.{ending}"))
    }

    /// Puts a flight in the vault. Gives the seal of the vault: send it to somebody else the same day. The page comes last: before it, a
    /// power cut leaves no flight.
    pub fn add(
        &self,
        name: &str,
        start_seconds: u64,
        recording: &Recording,
        key: &SecretKey,
    ) -> Result<(Flight, Seal), String> {
        let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_".contains(letter);
        if name.is_empty() || !name.chars().all(is_plain) {
            return Err(format!("{name:?}: a flight is named with letters, digits, - and _"));
        }
        let mut binder = Binder::open(&self.folder, &self.airline)?;
        let page = binder.count() + 1;
        let pieces = recording.pieces()?;
        let sealed = Sealed::of(names_of(pieces.len()), |minute| {
            // The names are the numbers of the minutes, from 0 on.
            Ok(pieces[minute.parse::<usize>().unwrap_or(usize::MAX)].as_slice())
        });
        let sealed = sealed.map_err(|error| error.to_string())?;
        for (ending, content) in
            [("flight", pieces.concat()), ("list", sealed.to_string().into_bytes())]
        {
            let path = self.file(page, ending);
            let written = replace(&path, Readers::OwnerOnly, &content);
            written.map_err(|error| named(&path, &error))?;
        }
        let flight = Flight {
            name: name.to_owned(),
            start_seconds,
            columns: recording.columns.clone(),
            seconds: recording.seconds.len(),
            line: sealed.line(),
            sizes: pieces.iter().map(Vec::len).collect(),
        };
        let seal = binder.add(flight.text().as_bytes(), key)?;
        Ok((flight, seal))
    }

    fn sealed(&self, page: u64) -> Result<Sealed, String> {
        let path = self.file(page, "list");
        let text = String::from_utf8_lossy(&read_small(&path, MOST_FLIGHT_BYTES)?).into_owned();
        Sealed::from_text(&text).map_err(|why| named(&path, &why))
    }

    /// The page of the flight of this name that was in the air at this time: the last one, if it was put in twice.
    fn find(
        &self,
        name: &str,
        time_seconds: u64,
        public_key: &[u8],
    ) -> Result<(u64, Flight), String> {
        let (mut found, mut unread) = (None, Vec::new());
        each_page(&self.folder, &self.airline, public_key, |number, page| {
            let flight = page.and_then(|page| Flight::read(&page));
            let flight = flight.map_err(|why| unread.push(format!("page {number}: {why}"))).ok();
            let is_it = |flight: &Flight| {
                let end = flight.start_seconds + flight.seconds as u64;
                flight.name == name && (flight.start_seconds..end).contains(&time_seconds)
            };
            if let Some(flight) = flight.filter(is_it) {
                found = Some((number, flight));
            }
        })?;
        found.ok_or_else(|| {
            let none = format!("no flight {name} was in the air on {}", written(time_seconds));
            // It may be on a page that nobody can read any more: the inquiry must not hear that there was no flight.
            let lost = unread.iter().map(|why| format!("\n{why}: it may be this one"));
            none + &lost.collect::<String>()
        })
    }

    /// Some minutes of a flight, each with its proof, and the signed page of the flight.
    pub fn extract(
        &self,
        name: &str,
        from_seconds: u64,
        minutes: usize,
        public_key: &[u8],
    ) -> Result<String, String> {
        let (page, flight) = self.find(name, from_seconds, public_key)?;
        let first =
            usize::try_from(from_seconds - flight.start_seconds).unwrap_or(0) / SECONDS_IN_A_MINUTE;
        let last = (first + minutes).min(flight.sizes.len());
        let sealed = self.sealed(page)?;
        let path = self.file(page, "flight");
        let whole = read_small(&path, MOST_FLIGHT_BYTES)?;
        let signed = read_small(&page_file(&self.folder, page), MOST_PAGE_BYTES)?;
        let mut extract = format!("{EXTRACT_TITLE}\n{}\n", hex::encode(&signed));
        for minute in first..last {
            let piece =
                whole.get(flight.place_of(minute)).ok_or_else(|| named(&path, &"it was cut"))?;
            let proof = sealed.prove(&minute.to_string())?;
            write!(extract, "\nminute {minute}\n{}\n{proof}", hex::encode(piece))
                .map_err(|error| error.to_string())?;
        }
        // What leaves the vault is checked as the inquiry will: a disk that lost a bit is seen here, and not at the hearing.
        open_extract(&extract, &self.airline, public_key)?;
        Ok(extract)
    }

    /// Reads the whole vault again. `kept` is the last seal that somebody else has: with it, a vault of last month shows.
    pub fn inspect(
        &self,
        public_key: &[u8],
        kept: Option<&Seal>,
    ) -> Result<(u64, Vec<String>), String> {
        let (mut good, mut faults, mut kept_is_here) = (0, Vec::new(), kept.is_none());
        each_page(&self.folder, &self.airline, public_key, |number, page| {
            let seal = page.as_ref().ok().map(|page| page.seal);
            kept_is_here |= seal.is_some() && seal.as_ref() == kept;
            match page.and_then(|page| self.check_flight(number, &Flight::read(&page)?)) {
                Ok(()) => good += 1,
                Err(why) => faults.push(format!("page {number}: {why}")),
            }
        })?;
        if !kept_is_here {
            faults.push(
                "the seal that you kept is not here: flights are gone, or this is an old vault"
                    .to_owned(),
            );
        }
        Ok((good, faults))
    }

    fn check_flight(&self, page: u64, flight: &Flight) -> Result<(), String> {
        let whole = read_small(&self.file(page, "flight"), MOST_FLIGHT_BYTES)?;
        let sealed = self.sealed(page)?;
        for minute in 0..flight.sizes.len() {
            let piece = whole.get(flight.place_of(minute)).unwrap_or_default();
            let is_right = sealed.prove(&minute.to_string())?.is_right_for(piece, &flight.line);
            if !is_right.map_err(|error| error.to_string())? {
                return Err(format!(
                    "{}: minute {minute} is not the one that was recorded",
                    flight.name
                ));
            }
        }
        Ok(())
    }

    pub fn last_seal(&self, public_key: &[u8]) -> Result<Seal, String> {
        let last = crate::signed_pages::last_number(&self.folder)?;
        Ok(read_page(&self.folder, last, &self.airline, public_key)?.seal)
    }
}

fn names_of(minutes: usize) -> Vec<String> {
    (0..minutes).map(|minute| minute.to_string()).collect()
}

/// What an extract proves, once every piece of it is good.
#[derive(Debug, PartialEq, Eq)]
pub struct Minutes {
    pub flight: Flight,
    pub from_seconds: u64,
    pub recording: Recording,
}

/// Checks an extract with the public key of the airline: no vault, no network, nobody to ask.
pub fn open_extract(extract: &str, airline: &str, public_key: &[u8]) -> Result<Minutes, String> {
    let mut parts = extract.split("\n\n");
    let head = parts.next().and_then(|head| head.trim_end().split_once('\n'));
    let (EXTRACT_TITLE, page) = head.ok_or("these are no minutes of a flight")? else {
        return Err("these are no minutes of a flight".to_owned());
    };
    let page = hex::decode(page).map_err(|_| "this page is damaged")?;
    let page =
        Page::from_bytes(&page, airline, public_key).map_err(|why| format!("the page: {why}"))?;
    let flight = Flight::read(&page)?;
    let mut seconds = Vec::new();
    let mut first = None;
    for part in parts {
        let mut lines = part.splitn(3, '\n');
        let mut next = || lines.next().ok_or("a minute is cut");
        let minute =
            next()?.strip_prefix("minute ").and_then(|number| number.parse::<usize>().ok());
        let minute =
            minute.filter(|minute| *minute < flight.sizes.len()).ok_or("a minute has no number")?;
        let expected = first.map_or(minute, |first| first + seconds.len() / SECONDS_IN_A_MINUTE);
        if minute != expected {
            return Err(format!("minute {expected} is missing"));
        }
        first.get_or_insert(minute);
        let piece = hex::decode(next()?).map_err(|_| format!("minute {minute} is damaged"))?;
        let proof = Proof::from_text(next()?)?;
        let is_right = proof
            .is_right_for(piece.as_slice(), &flight.line)
            .map_err(|error| error.to_string())?;
        // The place is in the proof: a true minute under the number of another one is refused.
        if !is_right || proof.place() != flight.place_in_words(minute) {
            return Err(format!("minute {minute} is not the one that was recorded"));
        }
        seconds.extend(open_piece(&piece, flight.columns.len(), flight.seconds_in(minute))?);
    }
    let first = first.ok_or("there is no minute in it")?;
    let from_seconds = flight.start_seconds + (first * SECONDS_IN_A_MINUTE) as u64;
    let recording = Recording { columns: flight.columns.clone(), seconds };
    Ok(Minutes { flight, from_seconds, recording })
}

/// Writes an extract in a new file.
pub fn write_extract(path: &Path, extract: &str) -> Result<(), String> {
    write_new(path, Readers::Everybody, |file| file.write_all(extract.as_bytes()))
}
