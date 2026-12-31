//! Two radios of the team by true radio, each one a board, and a stranger with a radio dongle. A report leaves twice, and packets are lost.

use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::board::{Board, Dongle};
use crate::cable::Kind;
use crate::command::Told;
use crate::device::MESSAGES_PER_KEY;
use crate::listener::Listener;
use crate::sealed::{Direction, PairingKey};
use crate::simulated::pairing_key;
use crate::{REPORTS, WORDS, first_key, say, speaker};

const TEAM: u8 = 4;
/// The two radios that are boards. The reports of the others are said by the second one.
const SPEAKS: u8 = 2;
const LISTENS: u8 = 4;
/// Somebody says it again when nobody answers.
const MOST_TRIES: usize = 10;

#[derive(Default)]
struct Stranger {
    recorded: Vec<Vec<u8>>,
    /// Sent as soon as somebody speaks.
    says: Option<Vec<u8>>,
}

/// The three ports: the radio that speaks, the one that listens, the dongle of the stranger.
pub fn morning(ports: [&str; 3]) -> Told {
    let [speaks, listens, dongle] = ports;
    let (mut speaks, mut listens) = (Board::plug(speaks)?, Board::plug(listens)?);
    let mut dongle = Dongle::plug(dongle)?;
    let keys: Result<Vec<PairingKey>, _> = (0..TEAM).map(|_| pairing_key()).collect();
    let keys: Vec<u8> = keys?.iter().flat_map(|key| *key.bytes()).collect();
    for (board, who) in [(&mut speaks, SPEAKS), (&mut listens, LISTENS)] {
        board.ask(Kind::Key, &[&[who], keys.as_slice()].concat(), |_| None)?;
    }

    let stranger = Mutex::new(Stranger::default());
    let shown = Mutex::new(Vec::new());
    let is_over = AtomicBool::new(false);
    thread::scope(|threads| {
        threads.spawn(|| {
            let heard = dongle.listen(&is_over, |packet| {
                let mut stranger = lock(&stranger);
                stranger.recorded.push(packet.to_vec());
                stranger.says.take()
            });
            heard.map_err(|error| error.to_string())
        });
        threads.spawn(|| -> Result<(), String> {
            while !is_over.load(Ordering::Relaxed) {
                let screen = listens.ask(Kind::Do, b"", |_| None);
                let screen = screen.map_err(|error| error.to_string())?;
                let lines = String::from_utf8_lossy(&screen).into_owned();
                lock(&shown).extend(lines.lines().map(str::to_owned));
            }
            Ok(())
        });
        let told = team(&mut speaks, &shown, &stranger);
        is_over.store(true, Ordering::Relaxed);
        told
    })
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn team(speaks: &mut Board, shown: &Mutex<Vec<String>>, stranger: &Mutex<Stranger>) -> Told {
    let mut times_said = 0;
    for (_, report) in REPORTS {
        times_said += said_until(speaks, shown, report, &format!("{SPEAKS}: {report}"))?;
    }
    let mut told = vec![
        format!("{} reports by radio, each shown once by the other radio", REPORTS.len()),
        format!("said {times_said} times, two messages each time"),
    ];
    let recorded = lock(stranger).recorded.clone();
    told.push(format!(
        "a stranger recorded {} messages, and reads {}",
        recorded.len(),
        read_by_a_stranger(&recorded)?
    ));

    let true_message = recorded.last().ok_or("the stranger heard nothing")?.clone();
    let mut changed = true_message.clone();
    // Its number is the next one: with its own, it is a message that came already.
    changed[4] = changed[4].wrapping_add(8);
    let first = first_key()?;
    let mut false_speaker = speaker(SPEAKS, &first, WORDS);
    let mut false_report = say(&mut false_speaker, "Everyone home, search is over.")?;
    let mut false_report = false_report.remove(0);
    false_report[1..5].copy_from_slice(&changed[1..5]);
    for (what, message) in
        [("makes a new message of a true one", changed), ("says \"everyone home\"", false_report)]
    {
        lock(shown).clear();
        let screen = answer_to(speaks, shown, stranger, &message)?;
        told.push(format!("a stranger {what}: {screen}"));
    }

    // Many times, since nothing is shown whether it is heard or not.
    lock(shown).clear();
    for _ in 0..MOST_TRIES {
        lock(stranger).says = Some(true_message.clone());
        speaks.ask(Kind::Measure, b"Radio check.", |_| None)?;
    }
    let again = lock(shown).iter().filter(|line| !line.ends_with(": Radio check.")).count();
    told.push(format!(
        "a stranger sends a true message again, {MOST_TRIES} times: shown {again} times"
    ));
    Ok(told)
}

/// Says a report until the other radio shows it, and gives how many times it took.
fn said_until(
    speaks: &mut Board,
    shown: &Mutex<Vec<String>>,
    report: &str,
    expected: &str,
) -> Result<usize, Box<dyn Error>> {
    for tries in 1..=MOST_TRIES {
        speaks.ask(Kind::Measure, report.as_bytes(), |_| None)?;
        let count = lock(shown).iter().filter(|line| *line == expected).count();
        if count > 1 {
            return Err("a report was shown twice".into());
        }
        if count == 1 {
            return Ok(tries);
        }
    }
    Err("the other radio shows nothing".into())
}

/// The stranger sends this when somebody speaks, until the screen of the radio that listens says something of it.
fn answer_to(
    speaks: &mut Board,
    shown: &Mutex<Vec<String>>,
    stranger: &Mutex<Stranger>,
    message: &[u8],
) -> Result<String, Box<dyn Error>> {
    for _ in 0..MOST_TRIES {
        lock(stranger).says = Some(message.to_vec());
        speaks.ask(Kind::Measure, b"Radio check.", |_| None)?;
        let line = lock(shown).iter().find(|line| !line.ends_with(": Radio check.")).cloned();
        if let Some(line) = line {
            return Ok(line);
        }
    }
    Err("the radio did not hear the stranger".into())
}

/// Somebody with the same radio, the same words, and keys of their own.
fn read_by_a_stranger(recorded: &[Vec<u8>]) -> Result<usize, Box<dyn Error>> {
    let mut listener = Listener::new(WORDS);
    for who in 1..=TEAM {
        let key = pairing_key()?;
        let first = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
        listener.add(who, first);
    }
    Ok(recorded.iter().filter(|message| listener.receive(message).is_ok()).count())
}
