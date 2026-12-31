//! The controller of a brake, in two halves of flash. A new calibration goes in the half that is not in use, and is used once it is whole
//! and checked there. The power may go at any moment: the car starts with the old one.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::Sha256;

use crate::calibration::{Calibration, MOST_CALIBRATION_BYTES, Refusal, Team, check};
use crate::files::{Readers, create_again, named, open_lock, read_small, replace};
use crate::turn::take_turn;

const HALVES: [&str; 2] = ["half-a", "half-b"];
/// Which half is in use, and the version in it: five bytes, then four that check them, written in one go, last.
const IN_USE: &str = "in-use";
const IN_USE_BYTES: usize = 5;
const CHECK_BYTES: usize = 4;
const LOCK: &str = "lock";
/// A calibration, its head, and three signatures.
const MOST_IMAGE_BYTES: usize = MOST_CALIBRATION_BYTES + 32 + 3 * 5_778;

pub struct Controller {
    flash: PathBuf,
    unit: String,
    team: Team,
}

#[derive(Clone, Copy)]
struct InUse {
    half: u8,
    version: u32,
}

/// The small record.
enum Record {
    Missing,
    /// One bit is enough: what it says is not believed.
    Damaged,
    Good(InUse),
}

impl Controller {
    /// `team` is burnt at the factory: a calibration never changes the keys that it is checked with.
    pub fn new(flash: &Path, unit: &str, team: Team) -> Result<Self, String> {
        fs::create_dir_all(flash).map_err(|error| named(flash, &error))?;
        Ok(Self { flash: flash.to_owned(), unit: unit.to_owned(), team })
    }

    /// Checks a new calibration, writes it in the other half, checks what the flash holds, then uses it. Gives its version.
    pub fn install(&self, image: &[u8]) -> Result<u32, String> {
        let _alone = self.hold()?;
        let in_use = match self.record()? {
            Record::Good(in_use) => Some(in_use),
            Record::Missing | Record::Damaged => None,
        };
        // The record or a half may have lost a bit: what is left of them says how far this car went, and an older version never comes back.
        let halves = [0, 1].map(|half| self.version_in(half));
        let highest =
            halves.into_iter().chain([in_use.map(|in_use| in_use.version)]).max().flatten();
        // The last version does not start, because of that bit or of a cut before the record was written: it is welcome again.
        let starts = self.start(|calibration| calibration.version).ok();
        let newer_than = highest.map(|version| version - u32::from(starts != highest).min(version));
        let told = |why| match (why, starts.or(highest)) {
            (Refusal::NotNewer { version, .. }, Some(installed)) => {
                Refusal::NotNewer { version, installed }.to_string()
            }
            (why, _) => why.to_string(),
        };
        let new = check(image, &self.unit, &self.team, newer_than).map_err(told)?;
        // Never over the last good one.
        let holds_the_last = highest.is_some() && halves[0] == highest;
        let half = in_use.map_or(u8::from(holds_the_last), |in_use| 1 - in_use.half);
        let path = self.half(half);
        let written = create_again(&path, Readers::Everybody).and_then(|mut file| {
            file.write_all(image)?;
            file.sync_all()
        });
        written.map_err(|error| named(&path, &error))?;
        // A bit that the flash did not take is seen now, and not on the road.
        let kept = read_small(&path, MOST_IMAGE_BYTES)?;
        check(&kept, &self.unit, &self.team, newer_than).map_err(|why| named(&path, &why))?;
        let record = [[half].as_slice(), &new.version.to_le_bytes()].concat();
        let record = [record.as_slice(), &check_of(&record)].concat();
        let path = self.flash.join(IN_USE);
        replace(&path, Readers::Everybody, &record).map_err(|error| named(&path, &error))?;
        Ok(new.version)
    }

    /// Each time the car starts: the calibration in use, checked again, for `drive`.
    pub fn start<Answer>(
        &self,
        drive: impl FnOnce(&Calibration<'_>) -> Answer,
    ) -> Result<Answer, String> {
        let in_use = match self.record()? {
            Record::Good(in_use) => in_use,
            Record::Missing if [0, 1].iter().all(|half| !self.half(*half).exists()) => {
                return Err("no calibration was ever installed".to_owned());
            }
            Record::Missing | Record::Damaged => {
                let why = "it does not say which calibration is in use: install the last one again";
                return Err(named(&self.flash.join(IN_USE), &why));
            }
        };
        let path = self.half(in_use.half);
        let image = read_small(&path, MOST_IMAGE_BYTES)?;
        let calibration =
            check(&image, &self.unit, &self.team, None).map_err(|why| named(&path, &why))?;
        if calibration.version != in_use.version {
            return Err(named(&path, &"an older calibration was put in the place of the last one"));
        }
        Ok(drive(&calibration))
    }

    /// Two installers at once would write in the same half.
    fn hold(&self) -> Result<File, String> {
        let path = self.flash.join(LOCK);
        let lock = open_lock(&path).map_err(|error| named(&path, &error))?;
        if take_turn(&lock).map_err(|error| named(&path, &error))? {
            Ok(lock)
        } else {
            Err(named(&self.flash, &"another program installs here"))
        }
    }

    fn half(&self, half: u8) -> PathBuf {
        self.flash.join(HALVES[usize::from(half)])
    }

    /// The version in this half, when its signatures are good.
    fn version_in(&self, half: u8) -> Option<u32> {
        let image = read_small(&self.half(half), MOST_IMAGE_BYTES).ok()?;
        check(&image, &self.unit, &self.team, None).ok().map(|calibration| calibration.version)
    }

    fn record(&self) -> Result<Record, String> {
        let path = self.flash.join(IN_USE);
        let record = match fs::read(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Record::Missing),
            read => read.map_err(|error| named(&path, &error))?,
        };
        let Some((said, check)) = record.split_first_chunk::<IN_USE_BYTES>() else {
            return Ok(Record::Damaged);
        };
        let [half @ 0..=1, version @ ..] = *said else { return Ok(Record::Damaged) };
        let version = u32::from_le_bytes(version);
        // A record of before has no check: the half that it names must hold the same version.
        let is_of_before = check.is_empty() && self.version_in(half) == Some(version);
        let is_good = is_of_before || *check == check_of(said);
        Ok(if is_good { Record::Good(InUse { half, version }) } else { Record::Damaged })
    }
}

fn check_of(said: &[u8]) -> [u8; CHECK_BYTES] {
    let [a, b, c, d, ..] = Sha256::digest(said);
    [a, b, c, d]
}
