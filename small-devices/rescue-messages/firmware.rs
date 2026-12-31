//! A radio of the team on a board. The computer plays its keyboard, its screen and its radio, over the cable: put yours in their place.

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::convert::Infallible;

use embedded_storage::nor_flash::NorFlash;

use crate::cable::{Cable, Kind, Wire};
use crate::device::{MESSAGES_PER_KEY, NotSaid, Speaker};
use crate::key_sectors::{KeySectors, SECTORS, read_alone, write_alone};
use crate::listener::{Listener, NotShown};
use crate::on_board::{Air, Computer, Stopped};
use crate::sealed::{Direction, KEY_BYTES, Kept, PairingKey, Saved, Sealer};

/// The same file in every radio.
pub const WORDS: &str = include_str!("words.txt");
/// What the screen says of a report that takes more than 255 messages.
const TOO_LONG: &[u8] = b"too long: say it in several reports";
/// The radios of the team have the numbers from 1 to this one.
pub const TEAM: u8 = 4;

struct Line<'flash, F> {
    who: u8,
    sectors: KeySectors<'flash, F>,
    present: Option<Saved>,
}

/// `keys_start` is where nine sectors start in the flash: one for the number of this radio, then two for the key of each.
pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    mut air: impl Air,
    flash: &RefCell<F>,
    keys_start: u32,
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let not_read = |_| Stopped("the flash is not read");
    let mut lines = Vec::new();
    for who in 1..=TEAM {
        let place = 1 + SECTORS * u32::from(who - 1);
        let opened = KeySectors::open(flash, keys_start + place * F::ERASE_SIZE as u32);
        let (sectors, present) = opened.map_err(not_read)?;
        lines.push(Line { who, sectors, present });
    }
    let known = read_alone(flash, keys_start).map_err(not_read)?;
    let who = if let Some(known) = known {
        computer.starts_again()?;
        known[0]
    } else {
        let (who, firsts) = computer.receives_a_key(|content| keys_of(content, lines.len()))?;
        for (line, first) in lines.iter_mut().zip(firsts) {
            line.sectors.write(&first)?;
            line.present = Some(first);
        }
        // The number comes last: a radio that has it has all the keys.
        write_alone(flash, keys_start, &[who])?;
        computer.done(b"")?;
        who
    };

    let mut listener = Listener::new(WORDS);
    let mut speaker = None;
    let mut others = Vec::new();
    for Line { who: speaks, sectors, present } in lines {
        let present = present.ok_or(Stopped("a radio of the team has no key"))?;
        if speaks == who {
            speaker = Some(Speaker::new(who, Sealer::new(present, sectors), WORDS));
        } else {
            listener.add(speaks, present);
            others.push((speaks, sectors));
        }
    }
    let mut speaker = speaker.ok_or(Stopped("this radio is not of the team"))?;
    loop {
        let heard = match computer.asks()? {
            // The keyboard. Each message leaves twice.
            (Kind::Measure, report) => {
                let mut heard = Vec::new();
                let messages = match speaker.say(&String::from_utf8_lossy(&report)) {
                    Ok(messages) => messages,
                    Err(NotSaid::TooLong) => {
                        computer.done(TOO_LONG)?;
                        continue;
                    }
                    Err(NotSaid::NotSealed(reason)) => return Err(reason.into()),
                };
                for message in messages {
                    for _ in 0..2 {
                        heard.extend(air.exchange(&mut computer, &message)?);
                    }
                }
                heard
            }
            (Kind::Radio, message) => Vec::from([message]),
            // The rest of the time, it listens.
            _ => air.listen(),
        };
        let mut shown = Vec::new();
        for message in heard {
            match listener.receive(&message) {
                Ok(Some(heard)) => {
                    // The present key of who spoke goes in the flash before the report is shown.
                    let line = others.iter_mut().find(|(speaks, _)| *speaks == heard.who);
                    if let Some(((_, sectors), saved)) = line.zip(listener.saved(heard.who)) {
                        sectors.write(saved)?;
                    }
                    let late = if heard.is_late { "late, " } else { "" };
                    shown.push(alloc::format!("{late}{}: {}", heard.who, heard.report));
                }
                Ok(None) => {}
                Err(reason) => shown.push(told_of(&reason)),
            }
        }
        computer.done(shown.join("\n").as_bytes())?;
    }
}

/// At the car park, over the cable: the number of this radio, then a key for each one of the team.
fn keys_of(content: &[u8], team: usize) -> Option<(u8, Vec<Saved>)> {
    let (who, keys) = content.split_first()?;
    let firsts: Option<Vec<Saved>> = keys
        .chunks(KEY_BYTES)
        .map(|key| PairingKey::new(key).ok()?.start(Direction::FromDevice, MESSAGES_PER_KEY))
        .collect();
    firsts.filter(|firsts| firsts.len() == team).map(|firsts| (*who, firsts))
}

pub fn told_of(reason: &NotShown) -> String {
    match reason {
        NotShown::Unknown => String::from("nothing is shown: nobody of this mission"),
        NotShown::Refused(refusal) => alloc::format!("nothing is shown: {refusal}"),
        NotShown::OtherWords(error) => {
            alloc::format!("nothing is shown: another words.txt, {error}")
        }
    }
}
