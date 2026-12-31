//! A post: it sends what its concentrator heard, as often as it takes, and in the evening it makes sure that the centre has the same day.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;

use bitcoin2050_private_line::{CallError, KnownPeer};
use bitcoin2050_swiftsync::SharedSecret;

use crate::centre::{Kept, SECRET_BYTES};
use crate::lists::Printer;
use crate::readings::{Contradiction, DaySums, Reading, in_drawers};

/// 40 kilobytes: one step of the disk at the centre.
const READINGS_IN_A_MESSAGE: usize = 2_000;

/// How a day ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Evening {
    /// Both ends have the same readings.
    Closed { readings: u64, drawers_said_again: usize },
    /// They do not, and saying it all again changes nothing: somebody has to look.
    Open { contradicted: Vec<Contradiction>, only_at_the_centre: u64 },
}

/// An open call to the centre.
pub struct Line {
    centre: KnownPeer,
    printer: Printer,
}

fn strange() -> CallError {
    CallError::Declined("the centre answered something else".to_owned())
}

impl Line {
    pub fn new(mut centre: KnownPeer) -> Result<Self, CallError> {
        let secret = centre.hear("secret")?;
        let secret: [u8; SECRET_BYTES] = secret.try_into().map_err(|_| strange())?;
        let printer = Printer::with_secret(&SharedSecret::from_bytes(secret));
        Ok(Self { centre, printer })
    }

    /// Everything that is told here is on the disk there. Cut before the answer? Send the same again: nothing counts twice.
    pub fn send(&mut self, readings: &[Reading]) -> Result<Kept, CallError> {
        let mut told = Kept::default();
        for some in readings.chunks(READINGS_IN_A_MESSAGE) {
            let bytes: Vec<u8> = some.iter().flat_map(|reading| reading.to_bytes()).collect();
            self.centre.say("readings", &bytes)?;
            let kept = self.centre.hear("kept")?;
            let kept = str::from_utf8(&kept).ok().and_then(Kept::read).ok_or_else(strange)?;
            told.new += kept.new;
            told.known += kept.known;
            told.contradicted.extend(kept.contradicted);
        }
        Ok(told)
    }

    /// Closes each day of these readings, which are all those that the post has of it.
    pub fn close(&mut self, readings: &[Reading]) -> Result<Vec<(u32, Evening)>, CallError> {
        let mut days: BTreeMap<u32, Vec<Reading>> = BTreeMap::new();
        for reading in readings {
            days.entry(reading.day()).or_default().push(*reading);
        }
        days.into_iter().map(|(day, readings)| Ok((day, self.close_day(day, &readings)?))).collect()
    }

    fn close_day(&mut self, day: u32, readings: &[Reading]) -> Result<Evening, CallError> {
        let ours = DaySums::of(readings, &self.printer);
        let closed =
            |drawers_said_again| Evening::Closed { readings: ours.count(), drawers_said_again };
        let Some((differs, _)) = self.compare(day, &ours)? else { return Ok(closed(0)) };
        let again = in_drawers(readings, &self.printer, &differs);
        let told = self.send(&again)?;
        let Some((_, at_the_centre)) = self.compare(day, &ours)? else {
            return Ok(closed(differs.iter().filter(|differs| **differs).count()));
        };
        // All that is here is there now: what is more was sent from here, and is here no longer.
        let only_at_the_centre = at_the_centre.saturating_sub(ours.count());
        Ok(Evening::Open { contradicted: told.contradicted, only_at_the_centre })
    }

    /// The drawers that differ, and how many readings the centre has. Nothing when the day is closed.
    fn compare(
        &mut self,
        day: u32,
        ours: &DaySums,
    ) -> Result<Option<([bool; 256], u64)>, CallError> {
        self.centre.say("close", format!("{day}\n{}", ours.text()).as_bytes())?;
        let (word, theirs) = self.centre.hear_any()?;
        if word == "closed" {
            return Ok(None);
        }
        let theirs = str::from_utf8(&theirs).ok().and_then(|theirs| ours.against(theirs));
        theirs.map(Some).ok_or_else(strange)
    }

    /// Everything was heard: a goodbye that is lost changes nothing.
    pub fn hang_up(self) {
        self.centre.hang_up().ok();
    }
}
