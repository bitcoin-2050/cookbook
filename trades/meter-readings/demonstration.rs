//! Two posts of an electricity network, a line that is cut, and those who would rather that a meter had said something else.

use std::net::SocketAddr;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use bitcoin2050_private_line::{CallError, Caller};

use crate::attacker::Attack;
use crate::centre::{Centre, PURPOSE, answer_a_post};
use crate::clock::seconds_of;
use crate::office::Office;
use crate::post::Line;
use crate::readings::{Reading, SECONDS_IN_A_QUARTER};
use crate::stage::Stage;
use crate::{day_in_words, evening_in_words, in_words};

pub const NORTH: &str = "post-07";
pub const SOUTH: &str = "post-12";
const NOW: &str = "2027-06-13 00:05";
const FIRST_QUARTER: &str = "2027-06-12 00:00";

/// The centre, and the office that answers for it.
pub struct Network {
    pub centre: Arc<Mutex<Centre>>,
    pub office: Office,
}

/// A day of these meters: an index for each quarter of an hour.
pub fn day_of(meters: RangeInclusive<u64>) -> Vec<Reading> {
    let first = seconds_of(FIRST_QUARTER).unwrap_or(0) / SECONDS_IN_A_QUARTER;
    let first = u32::try_from(first).unwrap_or(0);
    let of_a_meter = |meter: u64| {
        let index_wh =
            move |place: u64| meter * 1_000 + place * (30 + meter % 40) + place * place % 7;
        (0..96).map(move |place| Reading {
            meter,
            quarter: first + place,
            index_wh: index_wh(u64::from(place)),
        })
    };
    meters.flat_map(of_a_meter).collect()
}

impl Network {
    pub fn open() -> Result<Self, String> {
        Self::open_in(Stage::new("meter-readings")?, "centre-of-readings")
    }

    pub fn open_in(stage: Stage, folder: &str) -> Result<Self, String> {
        let folder = stage.at(folder);
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let centre = Arc::new(Mutex::new(Centre::open(&folder)?));
        let served = Arc::clone(&centre);
        let office = Office::open(stage, PURPOSE, move |post| {
            // A call that is cut or refused is over: the post calls again.
            post.and_then(|mut post| answer_a_post(&served, &mut post, || seconds_of(NOW))).ok();
        })?;
        Ok(Self { centre, office })
    }

    /// One call of a post, at the office itself or at the address of somebody who stands on the way.
    pub fn call<Done>(
        &self,
        address: SocketAddr,
        post: &Caller,
        work: impl FnOnce(&mut Line) -> Result<Done, CallError>,
    ) -> Result<Done, String> {
        let mut line =
            Line::new(self.office.call(post, address)?).map_err(|why| why.to_string())?;
        let done = work(&mut line).map_err(|why| why.to_string())?;
        line.hang_up();
        Ok(done)
    }

    pub fn send(&self, post: &Caller, readings: &[Reading]) -> String {
        let kept = self.call(self.office.address, post, |line| line.send(readings));
        kept.map_or_else(|why| why, |kept| in_words(&kept))
    }

    pub fn close(&self, post: &Caller, readings: &[Reading]) -> String {
        let days = self.call(self.office.address, post, |line| line.close(readings));
        let in_words = |days: Vec<_>| {
            days.iter().map(|(_, evening)| evening_in_words(evening)).collect::<Vec<_>>().join("\n")
        };
        days.map_or_else(|why| why, in_words)
    }

    pub fn table(&self) -> Result<String, String> {
        let table = self.centre.lock().unwrap_or_else(PoisonError::into_inner).table()?;
        let line =
            |((_, post), day): (&(u32, String), &_)| format!("{post}  {}", day_in_words(day));
        Ok(table.iter().map(line).collect::<Vec<_>>().join("\n"))
    }

    pub fn alarms(&self, folder: &str) -> Result<String, String> {
        let path = self.office.stage.at(folder).join("alarms.txt");
        std::fs::read_to_string::<&Path>(&path).map_err(|error| error.to_string())
    }
}

pub fn play() -> Result<Vec<String>, String> {
    let network = Network::open()?;
    let (north, south) = (network.office.friend(NORTH)?, network.office.friend(SOUTH)?);
    let (day_of_north, day_of_south) = (day_of(7_001..=7_250), day_of(12_001..=12_100));
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| {
        said.push(format!("{what}\n    {}", outcome.replace('\n', "\n    ")));
    };

    show("post-07 sends its day:", network.send(&north, &day_of_north));
    show("the answer was lost, it sends the day again:", network.send(&north, &day_of_north));
    show("in the evening:", network.close(&north, &day_of_north));

    let missing = day_of_south[500];
    let all_but_one = [&day_of_south[..500], &day_of_south[501..]].concat();
    let send = |address| network.call(address, &south, |line| line.send(&all_but_one));
    let (cut, _) = network.office.attacked(Attack::Change, send)?;
    let outcome = if cut.is_ok() { "IT IS TAKEN" } else { "the call ends" };
    show("somebody changes one bit of what post-12 sends:", outcome.to_owned());
    let (sent, loot) = network.office.attacked(Attack::Replay, send)?;
    let sent = sent.map_or_else(|why| why, |kept| in_words(&kept));
    let text = Reading::to_bytes(day_of_south[0]);
    let is_read = loot.bytes.windows(text.len()).any(|bytes| bytes == text);
    let read = if is_read { "THE READINGS" } else { "nothing" };
    show(
        "post-12 calls again, somebody listens, and says it all again later:",
        format!("{sent}, and they read {read}"),
    );
    show("in the evening, with a reading that never left:", network.close(&south, &day_of_south));
    show("post-12 loses that line of its file:", network.close(&south, &all_but_one));

    let mut lowered = day_of_north.clone();
    lowered[1_000].index_wh -= 900;
    show("somebody takes 900 Wh off a meter at post-07:", network.close(&north, &lowered));
    let stolen = Reading { index_wh: 0, ..day_of_north[1_000] };
    show("with the key of post-12, a meter of post-07 at zero:", network.send(&south, &[stolen]));
    let to_come = Reading { quarter: missing.quarter + 200, ..missing };
    show("and the index of the day after tomorrow:", network.send(&south, &[to_come]));
    show("the table of the centre:", network.table()?);
    show("its alarms:", network.alarms("centre-of-readings")?.trim_end().to_owned());
    Ok(said)
}
