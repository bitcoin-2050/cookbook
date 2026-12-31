//! The last things that happened, each with its number. Whoever was cut off says where they were, and goes on from there: they miss
//! nothing, and see nothing twice.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::array::TryFromSliceError;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// What a thing takes in the memory around its own bytes, more or less.
const BYTES_AROUND_EACH: usize = 100;

pub struct Recent<Thing> {
    kept: Mutex<Kept<Thing>>,
    added: Condvar,
    most_bytes: usize,
    /// Drawn when the program starts: the numbers begin again then.
    start: [u8; 8],
}

struct Kept<Thing> {
    things: VecDeque<(usize, Thing)>,
    bytes: usize,
    /// How many there were, those that are gone included.
    count: u64,
}

/// Where somebody is: the start that they know, and the number of the thing that comes next. Without a start, they are new.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub start: Vec<u8>,
    pub next: u64,
}

impl Place {
    pub fn read(start: &[u8], next: &[u8]) -> Result<Self, TryFromSliceError> {
        Ok(Self { start: start.to_vec(), next: number_in(next)? })
    }
}

pub fn number_in(bytes: &[u8]) -> Result<u64, TryFromSliceError> {
    Ok(u64::from_le_bytes(bytes.try_into()?))
}

impl<Thing: Clone> Recent<Thing> {
    /// The oldest go when all of them take more than `most_bytes`.
    pub fn new(most_bytes: usize) -> Result<Self, getrandom::Error> {
        let mut start = [0; 8];
        getrandom::fill(&mut start)?;
        let kept = Mutex::new(Kept { things: VecDeque::new(), bytes: 0, count: 0 });
        Ok(Self { kept, added: Condvar::new(), most_bytes, start })
    }

    pub fn add(&self, thing: Thing, bytes: usize) {
        let mut kept = self.lock();
        let bytes = bytes + BYTES_AROUND_EACH;
        kept.things.push_back((bytes, thing));
        kept.bytes += bytes;
        kept.count += 1;
        while kept.bytes > self.most_bytes {
            let Some((bytes, _)) = kept.things.pop_front() else {
                break;
            };
            kept.bytes -= bytes;
        }
        self.added.notify_all();
    }

    /// Where somebody is who has seen all of it.
    pub fn now(&self) -> Place {
        Place { start: self.start.to_vec(), next: self.lock().count }
    }

    /// Where to go on from. Somebody new begins with what comes from now on. Somebody who knew this program before it was started
    /// again has seen nothing of this start: all that is kept is for them.
    pub fn place_after(&self, known: &Place) -> Place {
        match known.start.as_slice() {
            [] => self.now(),
            start if start == self.start => known.clone(),
            _ => Place { next: 0, ..self.now() },
        }
    }

    /// The first thing that is kept from this number on, with its number, or none after a while. A number above the one that was asked
    /// means that those in between are gone.
    pub fn next(&self, number: u64, patience: Duration) -> Option<(u64, Thing)> {
        let is_nothing_new = |kept: &mut Kept<Thing>| kept.count <= number;
        let waited = self.added.wait_timeout_while(self.lock(), patience, is_nothing_new);
        let (kept, _) = waited.unwrap_or_else(PoisonError::into_inner);
        let first = kept.count - kept.things.len() as u64;
        let number = number.max(first);
        let (_, thing) = kept.things.get(usize::try_from(number - first).ok()?)?;
        Some((number, thing.clone()))
    }

    /// A thread that stopped left the list whole.
    fn lock(&self) -> MutexGuard<'_, Kept<Thing>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
