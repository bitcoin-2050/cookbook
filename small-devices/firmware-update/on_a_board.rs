//! The update of `main.rs`, with the device on a board at the end of a cable, then the versions that a stranger offers.

use std::error::Error;
use std::fs;

use crate::board::{Board, Restarted};
use crate::cable::Kind;
use crate::command::{Told, write_new};
use crate::device::BLOCK_BYTES;
use crate::sealed::PairingKey;
use crate::server::{Release, Server, blocks, numbered, release};
use crate::simulated::{Simulated, pairing_key};
use crate::{
    DEVICE, HALF_BYTES, LOST_PERCENT, SEED_BYTES, new_secret_key, secret_key_of,
    told_of_the_update, two_versions,
};

/// The secret half of `example.public` comes out of it. Everybody has it: it signs the versions of this example, and nothing else.
pub const EXAMPLE_SEED: [u8; SEED_BYTES] = [1; SEED_BYTES];
/// What the board says and what it is asked: `STARTS`, `NOTHING_CAME` and `WHICH_VERSION` in `firmware.rs`.
const STARTS: &str = "the device starts on it";
const NOTHING_CAME: &[u8] = b"nothing came";
const WHICH_VERSION: &[u8] = b"which version";
/// A device counts the blocks of a version on two bytes.
const LONGEST_VERSION_BYTES: usize = u16::MAX as usize * BLOCK_BYTES;
/// More tries than that, and nobody answers.
const MOST_SILENCES: u32 = 5;

/// The version that runs, with its length in front: `probe-rs` or the emulator puts it in the flash of the board.
pub fn write_the_running_version(path: &str) -> Told {
    let running = numbered(&two_versions(1).0, 2);
    let length = u32::try_from(running.len())?.to_be_bytes();
    write_new(path, &[&length, running.as_slice()].concat())?;
    Ok(vec![format!("{path}: {} bytes", running.len())])
}

/// A program that fills its half of the flash, `half_bytes` long, with its number at the end: a device whose loader chooses between two
/// halves finds the number of each at the same place.
pub fn fill_a_half(program: &str, half_bytes: &str, version: &str, file: &str) -> Told {
    let mut bytes = fs::read(program).map_err(|error| format!("{program}: {error}"))?;
    let half_bytes: usize =
        half_bytes.parse().map_err(|_| format!("{half_bytes}: not a number of bytes"))?;
    if half_bytes > LONGEST_VERSION_BYTES {
        return Err(
            format!("{half_bytes} bytes: a version has {LONGEST_VERSION_BYTES} at most").into()
        );
    }
    let room = half_bytes.checked_sub(4).ok_or("a half holds more than four bytes")?;
    if bytes.len() > room {
        return Err(format!("{program}: {} bytes do not fit in {half_bytes}", bytes.len()).into());
    }
    bytes.resize(room, 0xFF);
    let version = version.parse().map_err(|_| format!("{version}: a version is a number"))?;
    write_new(file, &numbered(&bytes, version))?;
    Ok(vec![format!("{file}: version {version}, {half_bytes} bytes")])
}

/// Two true versions of the program of the board, that `fill_a_half` made: the older one runs already.
pub fn play_with(port: &str, running: &str, newer: &str) -> Told {
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let (running, newer) = (read(running)?, read(newer)?);
    let (mut board, key) = paired_board(port)?;
    let mut told = vec![format!("the board runs {}", which_version(&mut board)?)];
    told.extend(offers(&mut board, &key, &running, &newer)?);
    board.greet()?; // it has started again
    told.push(format!("the board runs {}", which_version(&mut board)?));
    Ok(told)
}

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn play(port: &str) -> Told {
    let (older, newer) = two_versions(1);
    let (mut board, key) = paired_board(port)?;
    offers(&mut board, &key, &numbered(&older, 2), &numbered(&newer, 3))
}

fn paired_board(port: &str) -> Result<(Board, PairingKey), Box<dyn Error>> {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    Ok((board, key))
}

fn which_version(board: &mut Board) -> Result<String, Box<dyn Error>> {
    Ok(String::from_utf8(board.ask(Kind::Do, WHICH_VERSION, |_| None)?)?)
}

/// What strangers offer, then the true version. `running` has the number 2, and `newer` the number 3.
fn offers(board: &mut Board, key: &PairingKey, running: &[u8], newer: &[u8]) -> Told {
    let secret_key = secret_key_of(&EXAMPLE_SEED)?;

    let mut told = Vec::new();
    let room = newer.len().max(HALF_BYTES);
    // The stranger comes first: the true version must still pass after that.
    let strange = numbered(&two_versions(2).1, 9);
    let their_key = new_secret_key()?;
    let theirs = || release(running, &strange, room, &their_key);
    let (first, _) = two_versions(3);
    let (oldest, old) = (numbered(&first, 0), numbered(&first, 1));
    let mut renumbered = release(&oldest, &old, room, &secret_key)?;
    renumbered.older_version = 2;
    renumbered.offer[..4].copy_from_slice(&9_u32.to_be_bytes());
    renumbered.blocks = blocks(running, &old)?;
    let old_release = Release { older_version: 2, ..release(&oldest, &old, room, &secret_key)? };
    let true_release = release(running, newer, room, &secret_key)?;
    told.extend(told_of_the_update(true_release.offer.len(), &true_release.blocks));

    for (who, their_pairing_key, release) in [
        ("a stranger offers a program, without the key", &pairing_key()?, theirs()?),
        ("the same, by one who copied the pairing key", key, theirs()?),
        ("they offer your version 1, that you signed", key, old_release),
        ("they say that it is version 9", key, renumbered),
        ("you offer your version 3", key, true_release),
    ] {
        told.push(format!("{who}: {}", offer(board, their_pairing_key, release)?));
    }
    Ok(told)
}

/// The device calls, and both talk until it starts on the version, or refuses it. When its power is cut, it calls again.
fn offer(board: &mut Board, key: &PairingKey, release: Release) -> Result<String, Box<dyn Error>> {
    let mut server = Server::new(release);
    server.pair(DEVICE, key.clone());
    let mut chance = Simulated::new(4);
    loop {
        match talk(board, &mut server, &mut chance) {
            Err(error) if error.is::<Restarted>() => board.greet()?,
            end => return end,
        }
    }
}

fn talk(
    board: &mut Board,
    server: &mut Server,
    chance: &mut Simulated,
) -> Result<String, Box<dyn Error>> {
    let mut silences = 0;
    let (_, mut waiting) = asked(board, Kind::Do, b"")?;
    loop {
        let mut answers = Vec::new();
        for message in std::mem::take(&mut waiting) {
            answers.extend(server.receive(DEVICE, &message).unwrap_or_default());
        }
        answers.retain(|_| chance.below(100) >= LOST_PERCENT);
        silences = if answers.is_empty() { silences + 1 } else { 0 };
        if silences == MOST_SILENCES {
            return Ok("the device calls, and gets no answer".to_owned());
        }
        for answer in answers {
            let (said, messages) = asked(board, Kind::Radio, &answer)?;
            if said == STARTS || said.starts_with("refused") {
                return Ok(said);
            }
            waiting.extend(messages);
        }
        if waiting.is_empty() {
            waiting = asked(board, Kind::Do, NOTHING_CAME)?.1;
        }
        if waiting.is_empty() {
            waiting = asked(board, Kind::Do, b"")?.1; // the answer to its call was lost
        }
    }
}

/// What the board said, and what it gave to its radio.
type Said = (String, Vec<Vec<u8>>);

fn asked(board: &mut Board, kind: Kind, content: &[u8]) -> Result<Said, Box<dyn Error>> {
    let mut messages = Vec::new();
    let said = board.ask(kind, content, |message| {
        messages.push(message.to_vec());
        None
    })?;
    Ok((String::from_utf8(said)?, messages))
}
