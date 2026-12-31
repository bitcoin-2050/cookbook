//! The reports of `main.rs`, through a radio on a board at the end of a cable: it speaks for the team 2, and listens to the others, which are
//! on your computer. Another radio, on your computer, has the same keys: both must say the same, to the last byte.

use crate::board::{Board, Exchanges};
use crate::cable::Kind;
use crate::command::Told;
use crate::device::MESSAGES_PER_KEY;
use crate::listener::Listener;
use crate::sealed::Direction;
use crate::simulated::pairing_key;
use crate::{REPORTS, WORDS, say, speaker};

/// The radio on the board.
const BOARD: u8 = 2;
const TEAM: u8 = 4;

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn morning(port: &str) -> Told {
    let mut board = Board::plug(port)?;
    let mut post = Listener::at_home(WORDS);
    let mut team = Vec::new();
    let mut keys = vec![BOARD];
    for who in 1..=TEAM {
        let key = pairing_key()?;
        keys.extend(key.bytes());
        let first = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
        post.add(who, first.clone());
        team.push(speaker(who, &first, WORDS));
    }
    board.ask(Kind::Key, &keys, |_| None)?;

    let (mut spoken, mut shown) = (0, 0);
    let mut air = Exchanges::default();
    for (who, report) in REPORTS {
        let messages = say(&mut team[usize::from(who) - 1], report)?;
        if who == BOARD {
            let mut heard = None;
            board.ask(Kind::Measure, report.as_bytes(), |message| {
                if let Ok(Some(whole)) = post.receive(message) {
                    heard = Some(whole.report);
                }
                air.add(message, None)
            })?;
            let twice: Vec<&Vec<u8>> = messages.iter().flat_map(|message| [message; 2]).collect();
            if !air.said.iter().rev().take(twice.len()).eq(twice.iter().rev().copied()) {
                return Err("the board says something else than the radio on the computer".into());
            }
            if heard.as_deref() != Some(report) {
                return Err("the post did not hear the board".into());
            }
            spoken += 1;
            continue;
        }
        for message in &messages {
            let screen = String::from_utf8(board.ask(Kind::Radio, message, |_| None)?)?;
            if screen != format!("{who}: {report}") {
                return Err(format!("the board shows {screen:?}").into());
            }
            let again = board.ask(Kind::Radio, message, |_| None)?;
            if !again.is_empty() {
                return Err("the board shows the same report twice".into());
            }
            shown += 1;
        }
    }
    let changed = {
        let mut message = say(&mut team[0], "everyone home")?.remove(0);
        message[10] ^= 1;
        String::from_utf8(board.ask(Kind::Radio, &message, |_| None)?)?
    };
    let bytes = air.bytes() / air.said.len();
    Ok(vec![
        format!("the board said {spoken} reports, {bytes} bytes each, sealed, twice"),
        "a radio on the computer says the same, to the last byte".to_owned(),
        format!("the board showed {shown} reports of the others, once each"),
        format!("a stranger changes one: {changed}"),
    ])
}
