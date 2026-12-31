//! In the hand of the ranger: calls the animal, takes the days that are missing, and draws the way on a map.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::Write;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use bitcoin2050_zstd::{DecoderLimits, decompress};

use crate::device::Fix;
use crate::key_files::{KeptFile, without_its_check};
use crate::numbers;
use crate::sealed::{Archive, Direction, KEY_BYTES, PairingKey, Saved};
use crate::session::{Calling, Heard, Random};

/// The four bytes that start every zstd frame, and that the collar does not send.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const MOST_OPENED_BYTES: u64 = 1024 * 1024;
/// The collar gives a position every five minutes. After a longer silence, nobody knows which way the animal went.
const LONGEST_STEP_MINUTES: u32 = 15;

/// What is known of one animal. Keep it from one walk to the next, in a file: what the collar gave once is not asked again.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// A day that was cut by the walk before comes a second time, whole: the same position counts once. Two that differ are both there, whatever
    /// their minutes.
    fixes: BTreeSet<Fix>,
    /// Of the collar that these numbers are about.
    mark: [u8; KEY_BYTES],
    /// The number of the first day that did not come yet.
    wanted: u32,
}

impl Known {
    pub fn to_bytes(&self) -> Vec<u8> {
        let rows: Vec<Fix> = self.fixes.iter().copied().collect();
        let mut bytes = self.wanted.to_be_bytes().to_vec();
        bytes.extend(self.mark);
        bytes.extend(numbers::to_bytes(&rows));
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (wanted, bytes) = bytes.split_first_chunk()?;
        let (mark, rows) = bytes.split_first_chunk()?;
        let rows: Vec<Fix> = numbers::from_bytes(rows)?;
        Some(Self {
            fixes: rows.into_iter().collect(),
            mark: *mark,
            wanted: u32::from_be_bytes(*wanted),
        })
    }

    /// What the last walk left, and nothing before the first one. A file that was cut or changed is an error: read as it is, it would draw a false way.
    pub fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
        let written = match fs::read(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            written => written.map_err(|error| format!("{}: {error}", path.display()))?,
        };
        let known = without_its_check(&written).and_then(Self::from_bytes);
        let advice = "Remove it, and the collar gives again the days that it still has";
        let path = path.display();
        known.ok_or_else(|| format!("{path}: this file was changed on the disk. {advice}").into())
    }

    /// After each walk. A cut of power, or a disk that is full, leaves what the walk before wrote.
    pub fn write(&self, path: &Path) -> Result<(), Box<dyn Error>> {
        let written = KeptFile(path.to_owned()).replace_with(&self.to_bytes());
        written.map_err(|error| format!("{}: {error}", path.display()).into())
    }
}

pub struct Track {
    known: Known,
    line: Calling,
    archive: Archive,
}

impl Track {
    /// `start` and `for_sessions` come from the pairing key of the collar. The first time, nothing is `known`. When the animal wears a new
    /// collar, its way of before stays, and the days are asked from the first one.
    pub fn new(start: Saved, for_sessions: PairingKey, mut known: Known) -> Option<Self> {
        let mark = for_sessions.mark()?;
        if known.mark != mark {
            (known.mark, known.wanted) = (mark, 0);
        }
        let line = Calling::new(for_sessions, Direction::ToDevice);
        Some(Self { known, line, archive: Archive::new(start) })
    }

    /// The call to send when the animal is near. It says the minute: the collar does not answer an old one.
    pub fn call(&mut self, minute: i32, random: Random) -> Option<Vec<u8>> {
        self.line.call(random, &minute.to_be_bytes())
    }

    /// Takes what the collar said, and gives what to send next: the number of the first day that did not come yet.
    pub fn hear(&mut self, message: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        if let Heard::Message(sealed) = self.line.open(message)? {
            let (number, fixes) = self.open(&sealed)?;
            self.known.fixes.extend(fixes);
            self.known.wanted = number.saturating_add(1);
        }
        let wanted = self.known.wanted.to_be_bytes();
        Ok(self.line.seal(&wanted).map_err(|_| "the collar did not answer")?)
    }

    /// What to write in a file after each walk.
    pub fn known(&self) -> &Known {
        &self.known
    }

    pub fn fixes(&self) -> impl Iterator<Item = &Fix> {
        self.known.fixes.iter()
    }

    /// A GPX file, which every map opens. The line stops where the positions stop, in a burrow or on a day that did not come, and begins again
    /// after it.
    pub fn to_gpx(&self) -> String {
        let mut gpx = String::from(
            "<?xml version=\"1.0\"?>\n<gpx version=\"1.1\" creator=\"gps-collar\" xmlns=\"http://www.topografix.com/GPX/1/1\">\n<trk><trkseg>\n",
        );
        let mut before = None;
        for [minute, latitude, longitude] in self.fixes() {
            if before.is_some_and(|before| minute.abs_diff(before) > LONGEST_STEP_MINUTES) {
                gpx.push_str("</trkseg><trkseg>\n");
            }
            before = Some(*minute);
            let (latitude, longitude) = (degrees(*latitude), degrees(*longitude));
            // Writing in a String never fails.
            let _ = writeln!(gpx, "<trkpt lat=\"{latitude:.5}\" lon=\"{longitude:.5}\"/>");
        }
        gpx + "</trkseg></trk>\n</gpx>\n"
    }

    /// The number of a day, and its positions.
    fn open(&mut self, sealed: &[u8]) -> Result<(u32, Vec<Fix>), Box<dyn Error>> {
        let (number, packed) = self.archive.open(sealed)?;
        let limits = DecoderLimits::for_output(MOST_OPENED_BYTES);
        let opened = decompress(&[&MAGIC, packed.as_slice()].concat(), &limits, None)?;
        Ok((number, numbers::from_bytes(&opened).ok_or("a day with a part of a position")?))
    }
}

fn degrees(hundred_thousandths: i32) -> f64 {
    f64::from(hundred_thousandths) / 100_000.0
}
