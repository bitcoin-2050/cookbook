//! Keeps five months of glucose in the 32 KB of a small reader, and shows them to a doctor, and to nobody else.
//!
//! `glucose-meter wear <key> <days> <memory>`: a reader worn that many days, with its new key and the copy of its memory in two files
//! `glucose-meter read <key> <memory>`: what the doctor sees
//! `glucose-meter board <port>`: half a year with the reader on a board at the end of a cable

extern crate alloc;

use std::convert::Infallible;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/board.rs"]
mod board;
#[path = "../shared/cable.rs"]
mod cable;
#[path = "../shared/command.rs"]
mod command;
mod device;
mod doctor;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/numbers.rs"]
mod numbers;
mod on_a_board;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/simulated.rs"]
mod simulated;

use command::{Told, counted, refuse_if_there, run, write_new};
use device::{Day, Diary, MEMORY_BYTES, MESSAGES_PER_KEY, NO_MEASURE, NotWritten};
use doctor::{is_cut_after_the_last, missing, read, stretches, summary};
use key_files::{new_key, read_key};
use sealed::{Direction, PairingKey, Saved, Sealer};
use simulated::{Flash, Simulated};

const MEASURES_PER_DAY: usize = 24 * 12;
const DAYS_PER_MONTH: u16 = 30;

fn main() -> ExitCode {
    run(|words| match words {
        ["wear", key, days, memory] => {
            let days = days.parse().map_err(|_| format!("{days}: not a number of days"))?;
            refuse_if_there(memory)?;
            wear(&new_key(Path::new(key))?, days, memory)
        }
        ["read", key, memory] => show(&read_key(Path::new(key))?, memory),
        ["board", port] => on_a_board::half_a_year(port),
        _ => Err(
            "usage: glucose-meter wear <key> <days> <memory> | read <key> <memory> | board <port>"
                .into(),
        ),
    })
}

/// What the pairing key starts with.
fn first(key: &PairingKey) -> Result<Saved, &'static str> {
    key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")
}

/// The two sectors of flash of a reader: the next key, and that of the oldest day on the screen.
#[derive(Clone)]
struct Reader {
    next: Flash,
    shown: Flash,
}

impl Reader {
    fn new(first: &Saved) -> Self {
        Self { next: Flash::new(first.clone()), shown: Flash::new(first.clone()) }
    }

    /// The reader starts.
    fn diary(&self, memory: &[u8]) -> Diary<Flash> {
        let sealer = Sealer::new(self.next.saved(), self.next.clone());
        Diary::new(memory, sealer, self.shown.saved(), self.shown.clone())
    }
}

fn wear(key: &PairingKey, days: u16, path: &str) -> Told {
    let mut memory = vec![0xFF; MEMORY_BYTES];
    let reader = Reader::new(&first(key)?);
    let mut diary = reader.diary(&memory);
    for day in worn(1, days) {
        diary.add(&day, |place, byte| memory[place] = byte).map_err(explained)?;
    }
    write_new(path, &memory)?;
    let plain_bytes = usize::from(days) * MEASURES_PER_DAY * 2;
    Ok(vec![
        format!(
            "{}: {plain_bytes} bytes of measures, in a memory of {MEMORY_BYTES}",
            counted(days.into(), "day")
        ),
        format!("the screen shows the last {}", diary.last_days(&memory).count()),
    ])
}

fn explained(reason: NotWritten<Infallible>) -> String {
    match reason {
        NotWritten::TooLong => "a day with too many measures".to_owned(),
        NotWritten::NotSealed(reason) => reason.to_string(),
    }
}

fn show(key: &PairingKey, path: &str) -> Told {
    let memory = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let first = first(key)?;
    let days = read(&memory, first.clone());
    if days.is_empty() {
        return Err(format!("{path}: no day that this key opens").into());
    }
    let mut told = Vec::new();
    if !memory.len().is_multiple_of(MEMORY_BYTES) {
        told.push(format!(
            "this copy has {} bytes, and the memory of the reader {MEMORY_BYTES}: read it whole",
            memory.len()
        ));
    }
    for (place, days) in stretches(&days).enumerate() {
        if place > 0 {
            told.push(format!("then the reader counted again, from day {}", days[0].number));
        }
        told.extend(told_of(days));
    }
    if let Some(last) = days.last().filter(|_| is_cut_after_the_last(&memory, first)) {
        told.push(format!("after day {}: a day cut by the battery, or damaged", last.number));
    }
    Ok(told)
}

/// Days that follow each other: which ones are missing, then each month.
fn told_of(days: &[Day]) -> Vec<String> {
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Vec::new();
    };
    let count = counted(days.len(), "day");
    let mut told = vec![format!("days {} to {}: {count}", first.number, last.number)];
    let missing: Vec<String> = missing(days)
        .into_iter()
        .map(|days| match days.into_inner() {
            (first, last) if first == last => format!("{first}"),
            (first, last) => format!("{first} to {last}"),
        })
        .collect();
    if !missing.is_empty() {
        told.push(format!("missing: {}", missing.join(", ")));
    }
    let month_of = |day: &Day| (last.number - day.number) / DAYS_PER_MONTH;
    for month in days.chunk_by(|one, next| month_of(one) == month_of(next)) {
        let Some(summary) = summary(month) else {
            continue;
        };
        told.push(format!(
            "{} from day {}: average {} mg/dL; below 70: {} %, in target: {} %, above 180: {} %",
            counted(month.len(), "day"),
            month[0].number,
            summary.average,
            summary.percent(summary.below),
            summary.percent(summary.in_target),
            summary.percent(summary.above)
        ));
    }
    told
}

/// Three meals a day raise the glucose for two hours. Every ten days the sensor is changed, and says nothing for an hour.
fn worn(seed: u64, count: u16) -> Vec<Day> {
    const MEALS: [usize; 3] = [90, 150, 234]; // half past seven, half past twelve, half past seven in the evening
    let mut noise = Simulated::new(seed);
    let mut glucose = 110;
    let mut day_of = |number: u16| {
        let measures = (0..MEASURES_PER_DAY)
            .map(|moment| {
                let since_meal = MEALS.iter().filter_map(|meal| moment.checked_sub(*meal)).min();
                let meal = if since_meal.is_some_and(|since| since < 10) { 10 } else { 0 };
                glucose += meal + noise.noise(2) + (104 - glucose) / 14;
                let is_changed = number % 10 == 9 && (120..132).contains(&moment);
                if is_changed { NO_MEASURE } else { glucose }
            })
            .collect();
        Day { number, measures }
    };
    (1..=count).map(&mut day_of).collect()
}

#[cfg(test)]
#[path = "../shared/board_in_a_thread.rs"]
mod board_in_a_thread;
#[cfg(test)]
#[path = "../shared/cut_flash.rs"]
mod cut_flash;
#[cfg(test)]
mod firmware;
#[cfg(test)]
#[path = "../shared/key_sectors.rs"]
mod key_sectors;
#[cfg(test)]
#[path = "../shared/on_board.rs"]
mod on_board;
#[cfg(test)]
mod tests;
