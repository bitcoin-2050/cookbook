//! Calls again when a connection ends, for a program that runs for months.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::thread;
use std::time::{Duration, Instant};

/// How long to wait before each call: longer and longer while they fail, so that a machine that is off, or that refuses us, is not
/// called without end.
#[derive(Debug, Clone, Copy)]
pub struct Pauses {
    pub shortest: Duration,
    pub longest: Duration,
    /// A call that lasted for so long had come through: the pauses begin again. Nobody waits for longer at a door that stays closed.
    pub a_good_call: Duration,
}

pub const PAUSES: Pauses = Pauses {
    shortest: Duration::from_secs(1),
    longest: Duration::from_secs(60),
    a_good_call: Duration::from_secs(10),
};

impl Pauses {
    /// The one that comes after a call. `call_lasted` counts the call alone, and not the pause before it.
    pub fn next(self, last_pause: Option<Duration>, call_lasted: Duration) -> Duration {
        match last_pause {
            Some(last_pause) if call_lasted < self.a_good_call => {
                (2 * last_pause).min(self.longest)
            }
            _ => self.shortest,
        }
    }

    /// Calls for ever, and says in `report` why each call ended.
    pub fn call_for_ever(
        self,
        address: &str,
        report: impl Fn(String),
        mut call: impl FnMut() -> Result<(), Box<dyn Error>>,
    ) -> ! {
        let mut pause = None;
        loop {
            let started = Instant::now();
            let ended = call().map_or_else(|error| error.to_string(), |()| "it hung up".to_owned());
            let next_pause = self.next(pause, started.elapsed());
            // The reason often starts with the address: once is enough.
            let reason = ended.strip_prefix(&format!("{address}: ")).unwrap_or(&ended);
            let seconds = next_pause.as_secs_f64();
            report(format!("{address}: {reason}, calling again in {seconds} s"));
            thread::sleep(next_pause);
            pause = Some(next_pause);
        }
    }
}

/// Calls for ever, a second after the first call that fails, and once a minute in the end.
pub fn for_ever(
    address: &str,
    report: impl Fn(String),
    call: impl FnMut() -> Result<(), Box<dyn Error>>,
) -> ! {
    PAUSES.call_for_ever(address, report, call)
}
