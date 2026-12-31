//! The reports of a rescue team, by a radio mesh that carries 237 bytes at a time and loses some of them.
//!
//! `rescue-messages`: a morning in the mountains, a stranger with a radio, and a radio that is lost
//! `rescue-messages <words> <report>`: what a report of yours takes, with your own file of words
//! `rescue-messages air <port> <port> <port>`: by true radio, with three boards: two radios of the team, and a stranger
//! `rescue-messages board <port>`: the same morning, with the radio of the team 2 on a board at the end of a cable

extern crate alloc;

use std::error::Error;
use std::fs;
use std::process::ExitCode;

#[path = "../shared/board.rs"]
mod board;
#[path = "../shared/cable.rs"]
mod cable;
#[path = "../shared/command.rs"]
mod command;
mod device;
/// For your command post: `read_key` gives the pairing keys that `device-keys` made.
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
mod listener;
mod on_a_board;
mod on_the_air;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/simulated.rs"]
mod simulated;

use command::{Told, run};
use device::{LARGEST_MESSAGE_BYTES, MESSAGES_PER_KEY, NotSaid, Speaker};
use listener::{Incomplete, Listener, NotShown};
use sealed::{Archive, Direction, Saved, Sealer};
use simulated::{Flash, Simulated, pairing_key};

/// The same file in every radio. Write yours: `words.txt`.
const WORDS: &str = include_str!("words.txt");
const LOST_PERCENT: i32 = 20;
const REPORTS: [(u8, &str); 5] = [
    (
        2,
        "Report from team 2 at 08:10. At the hut, 5 people, all well. Starting towards the couloir. Weather: fog, visibility 80 m, \
         wind 25 km/h from the west, temperature -4 C. Radio check, signal good.",
    ),
    (
        4,
        "Report from team 4 at 08:55. Dog team on site. Search area B finished, nothing found, moving to area C, below the north face.",
    ),
    (
        2,
        "Report from team 2 at 09:40. Position 45.8317, 6.8655, altitude 2410 m. Found 2 people, roped together. Time of the accident \
         07:50. Fall of 15 m. Person 1: man, about 55 years old. Conscious, knows name and place. Breathing 22, pulse 104, blood pressure \
         105/65, oxygen 93 %, temperature 35.1 C. Injury: fracture of the right leg, bleeding controlled. Cannot walk. Person 2: woman, \
         about 50 years old. Conscious, knows name and place. Breathing 18, pulse 88, oxygen 96 %, temperature 34.2 C. Injury: ankle, \
         hypothermia. Can walk with help.",
    ),
    (
        2,
        "Report from team 2 at 09:52. Given: oxygen, morphine 5 mg at 09:50, splint, 2 blankets. Request: stretcher, doctor, helicopter, \
         4 more people, rope 60 m. Landing zone 200 m below the couloir, marked with red panels, no power line.",
    ),
    (
        1,
        "Command post at 09:58. Helicopter cannot fly before 11:00, wind 60 km/h on the ridge. Team 4: go to team 2 with the stretcher, \
         the blankets and the rope. Avalanche danger below the couloir, slope not safe, do not cross, take the path of the hut. Doctor on \
         the way with 2 people, expected at the hut in 35 minutes. Next radio check at 10:30.",
    ),
];

const LONG_REPORT: &str = "Report from team 3 at 10:05. Coming down by the old couloir: 2 rucksacks, 1 red glove, \
    tracks of 3 persons, a phone that still rings, number hidden. Crevasse to the left of the big serac, 4 m wide, snow bridge broken \
    this night. We go around by the ridge, 40 minutes more. Batteries: radio 60 %, lamps full. Below the serac somebody answers when we \
    shout: we go there first.";

fn main() -> ExitCode {
    run(|words| match words {
        [] => morning(),
        ["air", speaks, listens, stranger] => on_the_air::morning([speaks, listens, stranger]),
        ["board", port] => on_a_board::morning(port),
        [words, report] => {
            let words = fs::read_to_string(words).map_err(|error| format!("{words}: {error}"))?;
            let messages = say(&mut speaker(1, &first_key()?, &words), report)?;
            let bytes: usize = messages.iter().map(Vec::len).sum();
            let (text, count) = (report.len(), messages.len());
            Ok(vec![format!("{text} bytes of text, messages: {count}, {bytes} bytes")])
        }
        _ => Err(
            "usage: rescue-messages [<words> <report> | board <port> | air <port> <port> <port>]"
                .into(),
        ),
    })
}

fn say(speaker: &mut Speaker<Flash>, report: &str) -> Result<Vec<Vec<u8>>, String> {
    speaker.say(report).map_err(|reason| match reason {
        NotSaid::TooLong => "this report takes more than 255 messages: cut it".to_owned(),
        NotSaid::NotSealed(reason) => reason.to_string(),
    })
}

/// At the car park, before the mission: a new key for each radio, that all the others receive too, by cable.
fn first_key() -> Result<Saved, Box<dyn Error>> {
    let key = pairing_key()?;
    Ok(key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?)
}

fn speaker(who: u8, first: &Saved, words: &str) -> Speaker<Flash> {
    Speaker::new(who, Sealer::new(first.clone(), Flash::new(first.clone())), words)
}

/// Gives what happened, one line for each step.
fn morning() -> Told {
    let mut told = Vec::new();
    let mut mesh = Simulated::new(2);
    let mut post = Listener::at_home(WORDS);
    let mut team = Vec::new();
    for who in 1..=4 {
        let first = first_key()?;
        post.add(who, first.clone());
        team.push(speaker(who, &first, WORDS));
    }
    let (mut on_the_air, mut lost, mut copies) = (Vec::new(), 0, 0);
    for (who, report) in REPORTS {
        let messages = say(&mut team[usize::from(who) - 1], report)?;
        let bytes: usize = messages.iter().map(Vec::len).sum();
        told.push(format!(
            "team {who}: {} bytes of text, {bytes} on the air, sealed",
            report.len()
        ));
        let mut heard = None;
        // Said twice, and each time by two ways across the mountain.
        for message in messages.iter().cycle().take(messages.len() * 4) {
            if mesh.below(100) < LOST_PERCENT {
                lost += 1;
                continue;
            }
            copies += 1;
            heard = post.receive(message).map_err(|reason| told_of(&reason))?.or(heard);
        }
        on_the_air.extend(messages);
        if heard.is_none_or(|heard| heard.report != report) {
            return Err(format!("the post did not hear the team {who}").into());
        }
    }
    let plain: usize =
        REPORTS.iter().map(|(_, report)| report.len().div_ceil(LARGEST_MESSAGE_BYTES)).sum();
    let (reports, sent) = (REPORTS.len(), on_the_air.len());
    told.push(format!("{reports} reports: {plain} messages as they are, {sent} packed and sealed"));
    told.push(format!(
        "copies lost: {lost}, copies that came: {copies}, and each report was read once"
    ));
    told.push(format!(
        "messages that the post did not hear: {}",
        (1..=4).map(|who| post.unheard(who)).sum::<u32>()
    ));
    told.push(String::new());
    told.extend(a_part_is_lost(&mut team[2], &mut post)?);
    told.push(String::new());
    told.extend(a_stranger_tries(&on_the_air, &mut team, &mut post)?);
    Ok(told)
}

/// A report that takes two messages, and the second one never comes. The post sees what came, and asks.
fn a_part_is_lost(team_3: &mut Speaker<Flash>, post: &mut Listener) -> Told {
    let messages = say(team_3, LONG_REPORT)?;
    let mut told =
        vec![format!("team 3: {} bytes of text, {} messages", LONG_REPORT.len(), messages.len())];
    post.receive(&messages[0]).map_err(|reason| told_of(&reason))?;
    for Incomplete { who, report } in post.incomplete() {
        let end: String = report.chars().skip(report.chars().count() - 50).collect();
        told.push(format!("team {who}, a report lacks a part: …{end}"));
    }
    for message in say(team_3, "Third person found, at the foot of the ridge. Send the doctor.")? {
        if let Some(heard) = post.receive(&message).map_err(|reason| told_of(&reason))? {
            told.push(format!("team 3 says it in other words: {}", heard.report));
            post.set_aside(heard.who);
        }
    }
    told.push(format!("reports that lack a part: {}", post.incomplete().count()));
    Ok(told)
}

/// Somebody with a radio of the same mesh, who heard everything.
fn a_stranger_tries(
    on_the_air: &[Vec<u8>],
    team: &mut [Speaker<Flash>],
    post: &mut Listener,
) -> Told {
    let shown = |post: &mut Listener, message: &[u8]| match post.receive(message) {
        Ok(Some(heard)) => format!("shown, {:?}", heard.report),
        Ok(None) => "nothing is shown".to_owned(),
        Err(reason) => format!("nothing is shown, {}", told_of(&reason)),
    };
    let mut told = Vec::new();
    let mut stranger = Listener::new(WORDS);
    for who in 1..=4 {
        stranger.add(who, first_key()?);
    }
    let read = on_the_air.iter().filter(|message| stranger.receive(message).is_ok()).count();
    told.push(format!(
        "a stranger listened all morning, and read {read} of the {} messages",
        on_the_air.len()
    ));
    let mut false_speaker = speaker(1, &first_key()?, WORDS);
    for _ in 0..5 {
        say(&mut false_speaker, "Radio check.")?;
    }
    let false_order = "Command post: everyone home, search is over.";
    let false_order = say(&mut false_speaker, false_order)?.remove(0);
    told.push(format!("they say \"everyone home\" for the post: {}", shown(post, &false_order)));
    told.push(format!("they send a true report again: {}", shown(post, &on_the_air[2])));

    // The team 4 loses its radio in the snow, and somebody finds it. It listens to all the others.
    let mut opened = 0;
    for who in 1..=4 {
        let mut thief = Archive::new(post.saved(who).ok_or("no such radio")?.clone());
        opened += on_the_air
            .iter()
            .filter(|message| message[0] == who && thief.open(&message[1..]).is_ok())
            .count();
    }
    told.push(format!(
        "they find the radio of team 4: with its keys, they read {opened} of these messages"
    ));
    let mut found = |report: &str| say(&mut team[3], report).map(|mut messages| messages.remove(0));
    let (before, after) = (found("Team 4: all well.")?, found("Team 4: go home.")?);
    told.push(format!("they speak in its place: {}", shown(post, &before)));
    post.forget(4);
    told.push(format!("the others forget this radio: {}", shown(post, &after)));
    Ok(told)
}

fn told_of(reason: &NotShown) -> String {
    match reason {
        NotShown::Unknown => "nobody of this mission".to_owned(),
        NotShown::Refused(refusal) => refusal.to_string(),
        NotShown::OtherWords(error) => format!("another words.txt: {error}"),
    }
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
