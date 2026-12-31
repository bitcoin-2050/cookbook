//! Weeks of positions wait in the collar of a wild animal, and go to the ranger who walks near, a few seconds at a time.
//!
//! `gps-collar <track.gpx>`: three weeks of an ibex, two walks, a poacher, and a file for your map
//! `gps-collar board <port>`: the same, with the collar on a board at the end of a cable

extern crate alloc;

use std::collections::BTreeSet;
use std::convert::Infallible;
use std::error::Error;
use std::process::ExitCode;

#[path = "../shared/board.rs"]
mod board;
#[path = "../shared/cable.rs"]
mod cable;
#[path = "../shared/command.rs"]
mod command;
mod device;
/// For your receiver: `read_key` gives the pairing key that `device-keys` made.
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
#[cfg(all(test, unix))]
#[path = "../../trades/shared/little_room.rs"]
mod little_room;
#[path = "../shared/numbers.rs"]
mod numbers;
mod on_a_board;
mod receiver;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/session.rs"]
mod session;
#[path = "../shared/simulated.rs"]
mod simulated;
#[cfg(test)]
#[path = "../../trades/shared/stage.rs"]
mod stage;

use command::{Told, refuse_if_there, run, write_new};
use device::{Collar, Fix, MESSAGES_PER_KEY, MINUTES_PER_DAY, Silent};
use receiver::{Known, Track};
use sealed::{Archive, Direction, PairingKey, Sealer};
use session::Random;
use simulated::{Flash, Simulated, pairing_key, random_bytes};

const DAYS: i32 = 21;
/// What the radio carries before the animal is behind the ridge, on the first walk.
const FIRST_WALK_BYTES: usize = 7_000;
const PLAIN_FIX_BYTES: usize = 3 * 4;

const USAGE: &str = "usage: gps-collar <track.gpx> | board <port>";

fn main() -> ExitCode {
    run(|words| match words {
        ["board", port] => on_a_board::three_weeks(port),
        ["--help" | "-h"] => Err(USAGE.into()),
        [path] => three_weeks(path),
        _ => Err(USAGE.into()),
    })
}

fn three_weeks(path: &str) -> Told {
    refuse_if_there(path)?;
    let fixes = weeks_of_an_ibex(1);
    let first_walk = fixes.iter().position(|fix| fix[0] > 14 * MINUTES_PER_DAY + 600);
    let (before, after) = fixes.split_at(first_walk.unwrap_or(fixes.len()));
    let key = pairing_key()?;
    let (mut collar, mut track) = paired(&key)?;
    let mut told = Vec::new();

    for (walk, fixes) in [("first", before), ("second", after)] {
        for fix in fixes {
            collar.add(*fix)?;
        }
        let minute = fixes.last().map_or(0, |fix| fix[0]);
        let radio_bytes = if walk == "first" { FIRST_WALK_BYTES } else { usize::MAX };
        track = restarted(&key, &track)?; // the receiver was off since the last walk
        let bytes = walk_near(&mut collar, &mut track, minute, radio_bytes)?;
        told.push(format!("{walk} walk: {bytes} bytes, {} days", days_of(&track)));
    }
    if !track.fixes().eq(&fixes) {
        return Err("the receiver has another track than the collar".into());
    }
    let sealed: usize = collar.memory().0.iter().map(Vec::len).sum();
    told.push(format!(
        "{} positions: {} bytes, {sealed} in the collar, sealed",
        fixes.len(),
        fixes.len() * PLAIN_FIX_BYTES
    ));
    write_new(path, track.to_gpx().as_bytes())?;
    told.push(format!("{path}: open it in your map"));
    told.push(String::new());
    told.extend(a_poacher_tries(&mut collar, &mut track)?);
    Ok(told)
}

fn days_of(track: &Track) -> usize {
    track.fixes().map(|fix| fix[0] / MINUTES_PER_DAY).collect::<BTreeSet<i32>>().len()
}

/// The collar and the receiver of the rangers, that received the same key by cable.
fn paired(key: &PairingKey) -> Result<(Collar<Flash>, Track), Box<dyn Error>> {
    let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
    let for_sessions = key.for_sessions().ok_or("no key for the sessions")?;
    let sealer = Sealer::new(start.clone(), Flash::new(start.clone()));
    let collar = Collar::new(sealer, for_sessions.clone());
    let track = Track::new(start, for_sessions, Known::default());
    Ok((collar, track.ok_or("no mark for this key")?))
}

/// The receiver starts again: what it wrote after the last walk is all that it knows.
fn restarted(key: &PairingKey, track: &Track) -> Result<Track, Box<dyn Error>> {
    let known = Known::from_bytes(&track.known().to_bytes()).ok_or("this is no track")?;
    let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
    let for_sessions = key.for_sessions().ok_or("no key for the sessions")?;
    Ok(Track::new(start, for_sessions, known).ok_or("no mark for this key")?)
}

fn random() -> Result<Random, Box<dyn Error>> {
    Ok(Random::new(random_bytes()?).map_err(|_| "no random bytes")?)
}

/// Takes the days that are missing, until the animal is too far. A day cut in the middle is asked again on the next walk.
fn walk_near(
    collar: &mut Collar<Flash>,
    track: &mut Track,
    minute: i32,
    radio_bytes: usize,
) -> Result<usize, Box<dyn Error>> {
    let mut received_bytes = 0;
    let mut to_say = track.call(minute, random()?).ok_or("the receiver cannot call")?;
    loop {
        let answer = match collar.hear(&to_say, minute, &random()?) {
            Ok(answer) => answer,
            Err(Silent::NothingMore) => return Ok(received_bytes),
            Err(reason) => return Err(told_of(&reason).into()),
        };
        received_bytes += answer.len();
        if received_bytes > radio_bytes {
            return Ok(received_bytes); // it is behind the ridge
        }
        to_say = track.hear(&answer)?;
    }
}

/// Somebody who looks for the animal, with the same radio, and who recorded the ranger.
fn a_poacher_tries(collar: &mut Collar<Flash>, track: &mut Track) -> Told {
    let now = DAYS * MINUTES_PER_DAY;
    let hears = |collar: &mut Collar<Flash>, call: &[u8], minute| -> Result<_, Box<dyn Error>> {
        Ok(match collar.hear(call, minute, &random()?) {
            Ok(_) => "the collar answers".to_owned(),
            Err(reason) => format!("silence, {}", told_of(&reason)),
        })
    };
    let (_, mut false_track) = paired(&pairing_key()?)?;
    let false_call = false_track.call(now, random()?).ok_or("no call")?;
    let mut told =
        vec![format!("a poacher calls the collar: {}", hears(collar, &false_call, now)?)];
    let call = track.call(now, random()?).ok_or("no call")?;
    let answer = collar.hear(&call, now, &random()?).map_err(|reason| told_of(&reason))?;
    told.push("the ranger calls: the collar answers".to_owned());
    // The poacher drowns in noise what the ranger says next, keeps it, and waits until he is gone.
    let kept_back = track.hear(&answer)?;
    for (what, message) in
        [("this call again", &call), ("what the collar did not hear", &kept_back)]
    {
        let heard = hears(collar, message, now + 60)?;
        told.push(format!("an hour later, the poacher sends {what}: {heard}"));
    }

    let (days, saved, for_sessions) = collar.memory();
    let from_the_other_key = for_sessions.start(Direction::FromDevice, MESSAGES_PER_KEY);
    let mut thieves = [saved.clone(), from_the_other_key.ok_or("no first key")?].map(Archive::new);
    let opened =
        days.iter().filter(|day| thieves.iter_mut().any(|thief| thief.open(day).is_ok())).count();
    told.push(format!(
        "they find a collar in the snow, and read its memory: it opens {opened} of the {} days",
        days.len()
    ));
    Ok(told)
}

fn told_of(reason: &Silent<Infallible>) -> String {
    match reason {
        Silent::Refused(refusal) => refusal.to_string(),
        Silent::OldCall => "this call is too old".to_owned(),
        Silent::HungUp => "the meeting is over".to_owned(),
        Silent::NothingMore => "nothing more to say".to_owned(),
        Silent::NotSealed(reason) => reason.to_string(),
    }
}

/// A position every five minutes: it eats, it climbs, it rests, and for some hours a day the cliff hides the sky.
fn weeks_of_an_ibex(seed: u64) -> Vec<Fix> {
    let mut noise = Simulated::new(seed);
    let (mut latitude, mut longitude) = (4_512_345, 612_345);
    let mut fixes = Vec::new();
    for minute in (0..DAYS * MINUTES_PER_DAY).step_by(5) {
        let hour = minute / 60;
        let steps = if hour % 24 < 5 || hour % 7 < 4 { 2 } else { 45 };
        latitude += noise.noise(steps);
        longitude += noise.noise(steps);
        let is_hidden = hour % 11 == 6;
        if !is_hidden {
            fixes.push([minute, latitude, longitude]);
        }
    }
    fixes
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
