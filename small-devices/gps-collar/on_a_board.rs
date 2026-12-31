//! The three weeks of `main.rs`, with the collar on a board at the end of a cable, two walks, and a poacher.

use std::error::Error;

use crate::board::Board;
use crate::cable::Kind;
use crate::command::Told;
use crate::receiver::Track;
use crate::simulated::pairing_key;
use crate::{
    FIRST_WALK_BYTES, MINUTES_PER_DAY, days_of, numbers, paired, random, weeks_of_an_ibex,
};

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn three_weeks(port: &str) -> Told {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let (_, mut track) = paired(&key)?;
    let fixes = weeks_of_an_ibex(1);
    let first_walk = fixes.iter().position(|fix| fix[0] > 14 * MINUTES_PER_DAY + 600);
    let (before, after) = fixes.split_at(first_walk.unwrap_or(fixes.len()));
    let mut told = Vec::new();
    for (walk, fixes, radio_bytes) in
        [("first", before, FIRST_WALK_BYTES), ("second", after, usize::MAX)]
    {
        for fix in fixes {
            board.ask(Kind::Measure, &numbers::to_bytes(&[*fix]), |_| None)?;
        }
        let minute = fixes.last().map_or(0, |fix| fix[0]);
        let bytes = walk_near(&mut board, &mut track, minute, radio_bytes)?;
        told.push(format!("{walk} walk: {bytes} bytes, {} days", days_of(&track)));
    }
    if !track.fixes().eq(&fixes) {
        return Err("the receiver has another track than the collar".into());
    }
    told.push(format!("{} positions went through the board, none is missing", fixes.len()));

    let now = fixes.last().map_or(0, |fix| fix[0]);
    let (_, mut false_track) = paired(&pairing_key()?)?;
    let false_call = false_track.call(now, random()?).ok_or("no call")?;
    let old_call = track.call(now - 60, random()?).ok_or("no call")?;
    for (who, call) in [("a poacher calls", false_call), ("a call of an hour ago", old_call)] {
        let answer = hears(&mut board, &call)?;
        let told_of = if answer.is_some() { "the collar answers" } else { "silence" };
        told.push(format!("{who}: {told_of}"));
    }
    Ok(told)
}

/// What the collar answers by radio, if it does.
fn hears(board: &mut Board, message: &[u8]) -> Result<Option<Vec<u8>>, Box<dyn Error>> {
    let mut answer = None;
    board.ask(Kind::Radio, message, |said| {
        answer = Some(said.to_vec());
        None
    })?;
    Ok(answer)
}

fn walk_near(
    board: &mut Board,
    track: &mut Track,
    minute: i32,
    radio_bytes: usize,
) -> Result<usize, Box<dyn Error>> {
    let mut received_bytes = 0;
    let mut to_say = track.call(minute, random()?).ok_or("the receiver cannot call")?;
    while let Some(answer) = hears(board, &to_say)? {
        received_bytes += answer.len();
        if received_bytes > radio_bytes {
            break; // it is behind the ridge
        }
        to_say = track.hear(&answer)?;
    }
    Ok(received_bytes)
}
