//! In the middle: takes the measures of many sensors, and gives each screen those that it wants.

#![allow(dead_code, reason = "a device takes a part of it, and a screen another")]

use std::collections::BTreeMap;
use std::error::Error;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use crate::link::{Line, Link, LinkError, Report, Speaker};
use crate::recent::{Place, Recent, number_in};

/// What a sensor says at once. A name and a measure are far below.
const LARGEST_MEASURE_BYTES: usize = 1024;
/// The hub adds the name of the sensor and a number: a measure that came in must go out to the screens.
const ADDED_FOR_THE_SCREENS_BYTES: usize = 128;
const LONGEST_SILENCE: Duration = Duration::from_secs(15);
/// A measure that is older says nothing of now.
const LONGEST_DELAY: Duration = Duration::from_secs(15);
/// For the screens whose line is cut: a day of ten sensors that measure every ten seconds.
const KEPT_BYTES: usize = 16 << 20;
/// `temperature`, `water`, `door`: a device that finds a new name for each measure would fill the memory.
pub const MOST_KINDS_OF_A_DEVICE: usize = 100;
/// How long a thread that has nothing to show waits before it looks whether its screen is still there.
const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);

/// What the hub and the sensors agree on.
pub fn line_of_the_sensors(report: Report) -> Line {
    let (largest_bytes, longest_silence) = (LARGEST_MEASURE_BYTES, LONGEST_SILENCE);
    let longest_delay = LONGEST_DELAY;
    Line { purpose: "sensor-hub 2, sensors", largest_bytes, longest_silence, longest_delay, report }
}

/// What the hub and the screens agree on.
pub fn line_of_the_screens(report: Report) -> Line {
    let largest_bytes = LARGEST_MEASURE_BYTES + ADDED_FOR_THE_SCREENS_BYTES;
    Line { purpose: "sensor-hub 2, screens", largest_bytes, ..line_of_the_sensors(report) }
}

/// One address, and the keys of those who come in there.
pub struct Door {
    pub line: Line,
    pub listener: TcpListener,
    pub keys: PathBuf,
}

/// Takes the measures at one door, and shows them at the other, for ever: the key of a sensor opens nothing to look at.
pub fn serve(sensors: Door, screens: Door) -> Result<(), Box<dyn Error>> {
    let hub = Arc::new(Hub { state: Mutex::default(), recent: Recent::new(KEPT_BYTES)? });
    let shown = Arc::clone(&hub);
    thread::spawn(move || {
        let Door { line, listener, keys } = screens;
        line.serve(&listener, &keys, move |_name, link| shown.welcome_a_screen(link))
    });
    let Door { line, listener, keys } = sensors;
    line.serve(&listener, &keys, move |name, link| {
        let visit = hub.arrives(name)?;
        let ended = hub.listen_to(name, link);
        hub.leaves(name, visit)?;
        ended
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measure {
    /// The name of the key, then what the sensor says that it measures: `kitchen/temperature`. For `kitchen/` alone, the hub speaks: is
    /// the kitchen here?
    pub what: String,
    pub value: String,
    /// Drawn by the sensor when it starts: its numbers begin again then.
    pub start: Vec<u8>,
    /// Counts the measures of this kind.
    pub number: u64,
    /// How many of this kind the sensor had to give up just before this one, while it had no hub. No hub ever had them.
    pub given_up: u64,
}

struct Hub {
    state: Mutex<State>,
    /// What comes, for the screens: each of them goes at its own pace.
    recent: Recent<Arc<Measure>>,
}

#[derive(Default)]
struct State {
    /// The last measure of each kind, for a screen that comes.
    latest: BTreeMap<String, Arc<Measure>>,
    /// Counts the times that a sensor came: a line that was cut may end long after the sensor is back.
    visits: BTreeMap<String, u64>,
}

impl Hub {
    fn listen_to(&self, name: &str, sensor: &mut Link) -> Result<(), Box<dyn Error>> {
        while let Some(message) = sensor.hear()? {
            let [start, number, given_up, kind, value] = message.as_slice() else {
                return Err("this is not a measure".into());
            };
            let (kind, value) = (str::from_utf8(kind)?, str::from_utf8(value)?.to_owned());
            if kind.is_empty() {
                return Err("a measure of what?".into());
            }
            let what = format!("{name}/{kind}");
            let (start, given_up) = (start.clone(), number_in(given_up)?);
            let measure = Measure { what, value, start, number: number_in(number)?, given_up };
            self.take(name, measure)?;
            // The sensor keeps a measure until it hears this.
            sensor.say(&[b"have", number])?;
        }
        Ok(())
    }

    /// A sensor that did not hear us sends its measure again: it counts once.
    fn take(&self, name: &str, measure: Measure) -> Result<(), Box<dyn Error>> {
        let mut state = lock(&self.state)?;
        let known = state.latest.get(&measure.what);
        if known.is_some_and(|last| last.start == measure.start && last.number >= measure.number) {
            return Ok(());
        }
        if known.is_none() {
            let own = format!("{name}/");
            let kinds =
                state.latest.range(own.clone()..).take_while(|(what, _)| what.starts_with(&own));
            if kinds.count() > MOST_KINDS_OF_A_DEVICE {
                return Err(format!("{MOST_KINDS_OF_A_DEVICE} kinds of measures at most").into());
            }
        }
        self.show_everywhere(&mut state, measure);
        Ok(())
    }

    fn show_everywhere(&self, state: &mut State, measure: Measure) {
        let bytes = measure.what.len() + measure.value.len();
        let measure = Arc::new(measure);
        state.latest.insert(measure.what.clone(), Arc::clone(&measure));
        self.recent.add(measure, bytes);
    }

    fn arrives(&self, name: &str) -> Result<u64, LinkError> {
        let mut state = lock(&self.state)?;
        let visit = state.visits.get(name).map_or(1, |visit| visit + 1);
        state.visits.insert(name.to_owned(), visit);
        self.says_of(&mut state, name, "is here");
        Ok(visit)
    }

    /// A sensor that burned, and one whose cable was cut, say nothing: the hub says it for them.
    fn leaves(&self, name: &str, visit: u64) -> Result<(), LinkError> {
        let mut state = lock(&self.state)?;
        if state.visits.get(name) == Some(&visit) {
            self.says_of(&mut state, name, "is gone");
        }
        Ok(())
    }

    fn says_of(&self, state: &mut State, name: &str, value: &str) {
        let what = format!("{name}/");
        let last = state.latest.get(&what);
        if last.is_some_and(|last| last.value == value) {
            return;
        }
        let number = last.map_or(0, |last| last.number + 1);
        let (value, start) = (value.to_owned(), self.recent.now().start);
        self.show_everywhere(state, Measure { what, value, start, number, given_up: 0 });
    }

    fn welcome_a_screen(self: &Arc<Self>, screen: &mut Link) -> Result<(), Box<dyn Error>> {
        let wanted = screen.hear()?.unwrap_or_default();
        let [prefix, start, next] = wanted.as_slice() else {
            return Err("this is not a screen".into());
        };
        let (prefix, known) = (str::from_utf8(prefix)?.to_owned(), Place::read(start, next)?);
        let hub = Arc::clone(self);
        // Each screen has a thread that speaks to it: a slow one holds nobody.
        screen.speaker().speak(move |screen| hub.show(screen, &prefix, &known))?;
        while screen.hear()?.is_some() {}
        Ok(())
    }

    /// What the screen has not seen, then the last measure of each kind, then what comes. The numbers of the measures tell the screen which
    /// ones it has shown already.
    fn show(&self, screen: &Speaker, prefix: &str, known: &Place) -> Result<(), LinkError> {
        // All three at one moment: a measure that came between two of them would be neither in the last ones nor in those to come.
        let (latest, now, place) = {
            let state = lock(&self.state)?;
            let latest: Vec<_> = state.latest.values().cloned().collect();
            (latest, self.recent.now().next, self.recent.place_after(known))
        };
        screen.say(&[b"from here", &place.start, &place.next.to_le_bytes()])?;
        let mut next = place.next;
        while next < now {
            let Some((number, measure)) = self.recent.next(next, Duration::ZERO) else {
                break;
            };
            next = number + 1;
            show_one(screen, prefix, next, &measure)?;
        }
        for measure in latest {
            show_one(screen, prefix, next, &measure)?;
        }
        loop {
            match self.recent.next(next, TIME_BETWEEN_LOOKS) {
                Some((number, measure)) => {
                    next = number + 1;
                    show_one(screen, prefix, next, &measure)?;
                }
                None => screen.still_here()?,
            }
        }
    }
}

fn show_one(screen: &Speaker, prefix: &str, next: u64, measure: &Measure) -> Result<(), LinkError> {
    let Measure { what, value, start, number, given_up } = measure;
    // Who wants `kitchen/temperature` wants to know that the kitchen is gone.
    let is_about_the_device = what.ends_with('/') && prefix.starts_with(what.as_str());
    if !what.starts_with(prefix) && !is_about_the_device {
        return Ok(());
    }
    let [next, number, given_up] = [next, *number, *given_up].map(u64::to_le_bytes);
    screen.say(&[b"measure", &next, what.as_bytes(), value.as_bytes(), start, &number, &given_up])
}

fn lock(state: &Mutex<State>) -> Result<MutexGuard<'_, State>, LinkError> {
    state.lock().map_err(|_| LinkError::Here("a thread stopped".to_owned()))
}
