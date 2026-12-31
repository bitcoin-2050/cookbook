//! The box in an antenna: it keeps its alarms while the line is down, tells them in their order, and obeys the centre once, if the order
//! is fresh.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bitcoin2050_private_line::KnownPeer;

use crate::centre::{Alarm, PIECE_BYTES, Severity, words_of_an_order};
use crate::files::{Readers, named, open_lock, replace};
use crate::outbox::Outbox;
use crate::turn::take_turn;

/// An order that took longer than this to come was held by somebody on the way: `restart the cell` is not for an hour later.
pub const OLDEST_ORDER: Duration = Duration::from_secs(5);
/// The file that holds the number of the last order that was obeyed.
const OBEYED: &str = "obeyed";

pub struct Site {
    alarms: Outbox,
    folder: PathBuf,
    pub oldest_order: Duration,
}

/// What a call did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub alarms: u64,
    pub obeyed: Vec<String>,
    pub refused: Vec<String>,
}

impl Site {
    pub fn open(folder: &Path) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
        let alarms = Outbox::open(&folder.join("alarms.waiting"))?;
        Ok(Self { alarms, folder: folder.to_owned(), oldest_order: OLDEST_ORDER })
    }

    /// What was behind the last whole line, and does not wait any more: show it.
    pub fn half_line(&self) -> &str {
        self.alarms.half_line()
    }

    /// Keeps an alarm, with the hour of this box. It is on the disk before its number is told. A call that is going on does not hold it.
    pub fn raise(&self, now_ms: u64, severity: Severity, text: &str) -> Result<u64, String> {
        self.alarms.add(&Alarm::new(now_ms, severity, text)?.line())
    }

    pub fn waiting(&self) -> Result<usize, String> {
        Ok(self.alarms.waiting_after(0)?.len())
    }

    /// One call at a time: two of them could do the same order at once.
    fn hold_the_line(&self) -> Result<File, String> {
        let path = self.folder.join("call.lock");
        let turn = open_lock(&path).map_err(|error| named(&path, &error))?;
        if take_turn(&turn).map_err(|error| named(&path, &error))? {
            Ok(turn)
        } else {
            Err(named(&self.folder, &"another call is going on"))
        }
    }

    /// The number of the last order that was obeyed.
    fn last_obeyed(&self) -> Result<u64, String> {
        let path = self.folder.join(OBEYED);
        if !path.exists() {
            return Ok(0);
        }
        let text = fs::read_to_string(&path).map_err(|error| named(&path, &error))?;
        text.trim().parse().map_err(|_| named(&path, &"this is no number"))
    }

    /// Tells the centre everything that it does not have, then does what it orders. `run` does an order, and is never called twice for one.
    pub fn report(
        &self,
        mut centre: KnownPeer,
        now_ms: u64,
        mut run: impl FnMut(&str),
    ) -> Result<Told, String> {
        let _turn = self.hold_the_line()?;
        let mut last_obeyed = self.last_obeyed()?;
        let mut told = Told::default();
        let line = |error: bitcoin2050_private_line::CallError| error.to_string();

        // 1. The hour of this box, for the centre to know how wrong it is, and the alarms that it does not have.
        centre.say("clock", now_ms.to_string().as_bytes()).map_err(line)?;
        let from = number_in(&centre.hear("from").map_err(line)?)?;
        let mut piece = String::new();
        for alarm in self.alarms.waiting_after(from)? {
            let text = format!("{} {}\n", alarm.number, alarm.text);
            if piece.len() + text.len() > PIECE_BYTES {
                centre.say("alarms", piece.as_bytes()).map_err(line)?;
                piece.clear();
            }
            piece.push_str(&text);
            told.alarms += 1;
        }
        centre.say("alarms", piece.as_bytes()).map_err(line)?;
        centre.say("end", b"").map_err(line)?;
        // 2. Forgotten here once they are on the disk there, and not before.
        self.alarms.forget_up_to(number_in(&centre.hear("kept").map_err(line)?)?)?;

        // 3. The orders.
        loop {
            let (word, bytes) = centre.hear_any().map_err(line)?;
            if word == "nothing more" {
                break;
            }
            let (number, order) = words_of_an_order(&bytes).ok_or("this is no order")?;
            if number <= last_obeyed {
                // Obeyed in a call that was cut before its answer.
                centre.say("obeyed", number.to_string().as_bytes()).map_err(line)?;
                continue;
            }
            if centre.said_ago() > self.oldest_order {
                centre.say("too old", number.to_string().as_bytes()).map_err(line)?;
                told.refused.push(order);
                continue;
            }
            // Written first: after a power cut, an order that restarts a cell is not done a second time.
            self.write_obeyed(number)?;
            last_obeyed = number;
            run(&order);
            centre.say("obeyed", number.to_string().as_bytes()).map_err(line)?;
            told.obeyed.push(order);
        }
        centre.hang_up().ok(); // everything was heard: a goodbye that is lost changes nothing
        Ok(told)
    }

    fn write_obeyed(&self, number: u64) -> Result<(), String> {
        let path = self.folder.join(OBEYED);
        let written = replace(&path, Readers::OwnerOnly, number.to_string().as_bytes());
        written.map_err(|error| named(&path, &error))
    }
}

fn number_in(bytes: &[u8]) -> Result<u64, String> {
    let number = str::from_utf8(bytes).ok().and_then(|text| text.parse().ok());
    number.ok_or_else(|| "the centre said something else than a number".to_owned())
}
