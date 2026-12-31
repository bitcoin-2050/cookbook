//! Updates a device by radio: only what changed is sent, and the device starts on it once all is there, signed by you, and newer.
//!
//! `firmware-update`: an update that goes through lost messages and cuts of power, and a stranger who has a radio
//! `firmware-update measure <older> <newer>`: what the update between two versions of yours would take
//! `firmware-update board <port>`: the same, with the device on a board at the end of a cable
//! `firmware-update running <file>`: the version that runs, to put in the flash of this board first
//! `firmware-update fill <program> <bytes> <version> <file>`: a true program, that fills a half of the flash, with its number
//! `firmware-update board <port> <running> <newer>`: the same, with two of these files, on a board that starts on the new one

extern crate alloc;

use std::convert::Infallible;
use std::error::Error;
use std::fs;
use std::process::ExitCode;

use bitcoin2050_shrincs::{
    FxmssStructure, KeyError, PublicKey, SecretKey, TreeShape, generate_keys, wipe,
};

#[path = "../shared/board.rs"]
mod board;
#[path = "../shared/cable.rs"]
mod cable;
#[path = "../shared/command.rs"]
mod command;
mod device;
/// For your server: `read_key` gives the pairing key that `device-keys` made.
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
mod on_a_board;
#[path = "../shared/sealed.rs"]
mod sealed;
mod server;
#[path = "../shared/session.rs"]
mod session;
#[path = "../shared/simulated.rs"]
mod simulated;

use command::{Told, run};
use device::{BLOCK_BYTES, LONGEST_SIGNATURE_BYTES, Next, NotTaken, OFFER_BYTES, Spare, Updater};
use sealed::{ADDED_BYTES, PairingKey};
use server::{Release, Server, blocks, numbered, release};
use session::Random;
use simulated::{Simulated, pairing_key, random_bytes};

const SEED_BYTES: usize = 48;
const FUNCTIONS: usize = 1_500;
const LOST_PERCENT: i32 = 10;
const DEVICE: u32 = 1;
/// A half of the flash of the devices.
const HALF_BYTES: usize = 512 * 1024;
/// After that many messages, the power goes.
const MESSAGES_BEFORE_A_CUT: usize = 30;

fn main() -> ExitCode {
    run(|words| match words {
        [] => play(),
        ["measure", older, newer] => measure(older, newer),
        ["board", port] => on_a_board::play(port),
        ["board", port, running, newer] => on_a_board::play_with(port, running, newer),
        ["fill", program, half_bytes, version, file] => {
            on_a_board::fill_a_half(program, half_bytes, version, file)
        }
        ["running", file] => on_a_board::write_the_running_version(file),
        _ => Err(
            "usage: firmware-update [measure <older> <newer> | board <port> [<running> <newer>] | \
                  running <file> | fill <program> <bytes> <version> <file>]"
                .into(),
        ),
    })
}

fn measure(older: &str, newer: &str) -> Told {
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let newer_bytes = read(newer)?;
    let blocks = blocks(&read(older)?, &newer_bytes)?;
    let mut told = vec![format!("{newer}: {} bytes", newer_bytes.len())];
    told.extend(told_of_the_update(OFFER_BYTES + LONGEST_SIGNATURE_BYTES, &blocks));
    Ok(told)
}

/// All that goes to each device by radio, when nothing is lost on the way.
fn told_of_the_update(offer_bytes: usize, blocks: &[Vec<u8>]) -> [String; 2] {
    let offer = offer_bytes + ADDED_BYTES;
    let changes: usize = blocks.iter().map(|block| block.len() + ADDED_BYTES).sum();
    let messages = 1 + blocks.len();
    [
        format!("the update: {} bytes in {messages} messages, sealed", offer + changes),
        format!("of which {offer} are the offer, with your signature, and {changes} what changed"),
    ]
}

/// Everything about a device that does not go with the power.
struct Device {
    running: Vec<u8>,
    pairing_key: PairingKey,
    public_key: PublicKey,
}

/// How a talk between a device and a server ends.
#[derive(Debug, PartialEq, Eq)]
enum End {
    Starts,
    PowerCut,
    Refused(String),
    /// The server has another key, or has forgotten this device.
    NoAnswer,
}

/// Gives what happened, one line for each step.
fn play() -> Told {
    // On your side, once: the key that signs. Its public half is in every device since the factory.
    let secret_key = new_secret_key()?;
    let (older, newer) = two_versions(1);
    let (running, newer) = (numbered(&older, 2), numbered(&newer, 3));
    let device =
        Device { running, pairing_key: pairing_key()?, public_key: secret_key.public_key() };
    let release = release(&device.running, &newer, HALF_BYTES, &secret_key)?;
    let mut told = vec![format!("the new version: {} bytes", release.length)];
    told.extend(told_of_the_update(release.offer.len(), &release.blocks));

    let mut server = Server::new(release);
    server.pair(DEVICE, device.pairing_key.clone());
    let mut flash = Flash::erased();
    let mut chance = Simulated::new(4);
    let mut cuts = 0;
    while talk(&device, &mut flash, &mut server, &mut chance)? == End::PowerCut {
        cuts += 1;
    }
    told.push(format!("after {cuts} cuts of power, the device starts on version 3"));
    if !flash.spare.starts_with(&newer) {
        return Err("the device has another version than the server".into());
    }
    told.push(String::new());
    told.extend(a_stranger_tries(&device, &secret_key)?);

    server.forget(DEVICE);
    let end = talk(&device, &mut Flash::erased(), &mut server, &mut chance)?;
    told.push(format!("the device is stolen, and you forget it: {}", told_of(&end)));
    Ok(told)
}

/// A stranger with a radio, and a server like yours.
fn a_stranger_tries(device: &Device, secret_key: &SecretKey) -> Told {
    let mut told = Vec::new();
    let mut offers =
        |who: &str, key: &PairingKey, release: Release| -> Result<(), Box<dyn Error>> {
            let mut server = Server::new(release);
            server.pair(DEVICE, key.clone());
            let (mut flash, mut chance) = (Flash::erased(), Simulated::new(5));
            let mut end = End::PowerCut;
            while end == End::PowerCut {
                end = talk(device, &mut flash, &mut server, &mut chance)?;
            }
            told.push(format!("{who}: {}", told_of(&end)));
            Ok(())
        };
    let strange = numbered(&two_versions(2).1, 9);
    let their_key = new_secret_key()?;
    let theirs = || release(&device.running, &strange, HALF_BYTES, &their_key);
    offers(
        "a stranger offers a program of their own, without the key",
        &pairing_key()?,
        theirs()?,
    )?;
    // They opened a device at the factory, and copied its pairing key.
    let key = &device.pairing_key;
    offers("the same, by one who copied the pairing key", key, theirs()?)?;

    // Version 1 was yours, and signed. It has a hole, that you closed since.
    let (first, _) = two_versions(3);
    let (older, old) = (numbered(&first, 0), numbered(&first, 1));
    let old_release = || -> Result<Release, Box<dyn Error>> {
        Ok(Release { older_version: 2, ..release(&older, &old, HALF_BYTES, secret_key)? })
    };
    offers("they offer your version 1, that you signed", key, old_release()?)?;
    let mut renumbered = old_release()?;
    renumbered.offer[..4].copy_from_slice(&9_u32.to_be_bytes());
    renumbered.blocks = blocks(&device.running, &old)?;
    offers("they say that it is version 9", key, renumbered)?;
    Ok(told)
}

/// The device calls, and both talk until it starts on the new version, refuses it, or has no more power.
fn talk(
    device: &Device,
    flash: &mut Flash,
    server: &mut Server,
    chance: &mut Simulated,
) -> Result<End, Box<dyn Error>> {
    let (running, pairing_key) = (&device.running, device.pairing_key.clone());
    let mut updater = Updater::new(running, flash, pairing_key, device.public_key);
    let mut messages = 0;
    let mut to_say = Vec::new();
    loop {
        if to_say.is_empty() {
            to_say = match updater.ask_again() {
                Ok(Next::Say(message)) => message,
                Ok(Next::Start) => return Ok(End::Starts),
                Ok(Next::Wait) => call(&mut updater)?,
                Err(reason) => return Ok(End::Refused(explained(&reason))),
            };
        }
        let Ok(answers) = server.receive(DEVICE, &to_say) else {
            return Ok(End::NoAnswer);
        };
        to_say.clear();
        for answer in answers {
            messages += 1;
            if messages == MESSAGES_BEFORE_A_CUT {
                return Ok(End::PowerCut);
            }
            if chance.below(100) < LOST_PERCENT {
                continue;
            }
            match updater.hear(&answer) {
                Ok(Next::Say(message)) => to_say = message,
                Ok(Next::Start) => return Ok(End::Starts),
                Ok(Next::Wait) => {}
                Err(reason) => return Ok(End::Refused(explained(&reason))),
            }
        }
    }
}

fn call(updater: &mut Updater<&mut Flash>) -> Result<Vec<u8>, Box<dyn Error>> {
    let random = Random::new(random_bytes()?).map_err(|_| "no random bytes: the device waits")?;
    Ok(updater.call(random).ok_or("the device cannot call")?)
}

fn told_of(end: &End) -> String {
    match end {
        End::Starts => "the device starts on it".to_owned(),
        End::PowerCut => "the power goes".to_owned(),
        End::Refused(reason) => format!("refused, {reason}"),
        End::NoAnswer => "the device calls, and gets no answer".to_owned(),
    }
}

fn explained(reason: &NotTaken<Infallible>) -> String {
    match reason {
        NotTaken::Refused(refusal) => refusal.to_string(),
        NotTaken::OldVersion => "it is not newer than the version that runs".to_owned(),
        NotTaken::NotExpected => "nobody asked for that".to_owned(),
        NotTaken::Damaged(reason) => format!("a block for another version: {reason}"),
        NotTaken::NotSigned => "it is not signed by you".to_owned(),
        NotTaken::TooLong => "it is too long for this device".to_owned(),
        NotTaken::NotWhole => "the blocks do not give what you signed".to_owned(),
        NotTaken::Flash(never) => match *never {},
    }
}

fn new_secret_key() -> Result<SecretKey, Box<dyn Error>> {
    let mut seed = [0; SEED_BYTES];
    getrandom::fill(&mut seed)?;
    let secret_key = secret_key_of(&seed);
    wipe(&mut seed);
    Ok(secret_key?)
}

/// The shape counts for the short signatures alone, which need a state.
fn secret_key_of(seed: &[u8; SEED_BYTES]) -> Result<SecretKey, KeyError> {
    Ok(generate_keys(seed, FxmssStructure::new(TreeShape::Unbalanced, 255)?))
}

/// The second half of the flash, and the sector of the marks.
struct Flash {
    spare: Vec<u8>,
    marks: Vec<u8>,
    version: Option<u32>,
}

impl Flash {
    fn erased() -> Self {
        Self { spare: vec![0xFF; HALF_BYTES], marks: vec![0xFF; BLOCK_BYTES], version: None }
    }
}

impl Spare for &mut Flash {
    type Error = Infallible;

    fn room(&self) -> usize {
        self.spare.len()
    }

    fn write(&mut self, block: u16, bytes: &[u8]) -> Result<(), Infallible> {
        let start = usize::from(block) * BLOCK_BYTES;
        self.spare[start..start + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    fn bytes(&self, length: usize) -> &[u8] {
        &self.spare[..length]
    }

    fn mark(&mut self, block: u16) -> Result<(), Infallible> {
        self.marks[usize::from(block)] = 0;
        Ok(())
    }

    fn is_marked(&self, block: u16) -> bool {
        self.marks[usize::from(block)] == 0
    }

    fn version(&self) -> Option<u32> {
        self.version
    }

    fn start(&mut self, version: u32) -> Result<(), Infallible> {
        self.marks.fill(0xFF);
        self.version = Some(version);
        Ok(())
    }
}

/// Two versions of a program, as a compiler makes them: the second has one more function in the middle, so that all those after it
/// have moved, and every call that passes over it has changed.
fn two_versions(seed: u64) -> (Vec<u8>, Vec<u8>) {
    let mut chance = Simulated::new(seed);
    let functions: Vec<Vec<Step>> = (0..=FUNCTIONS).map(|_| function(&mut chance)).collect();
    let added = FUNCTIONS / 2;
    let older: Vec<usize> = (0..=FUNCTIONS).filter(|number| *number != added).collect();
    let newer: Vec<usize> = (0..=FUNCTIONS).collect();
    (compiled(&functions, &older), compiled(&functions, &newer))
}

enum Step {
    Instruction(u16),
    /// Calls another function, by its number.
    Call(usize),
}

fn function(chance: &mut Simulated) -> Vec<Step> {
    let length = 20 + chance.below(140);
    (0..length)
        .map(|_| match chance.below(12) {
            0 => Step::Call(chance.below(FUNCTIONS as u32).unsigned_abs() as usize),
            // A few instructions come all the time, and most of them seldom.
            _ => Step::Instruction((chance.below(300) * chance.below(200)).unsigned_abs() as u16),
        })
        .collect()
}

/// The bytes of a program made of these functions, in this order. A call holds the distance to the function that it calls.
fn compiled(functions: &[Vec<Step>], order: &[usize]) -> Vec<u8> {
    let mut starts = vec![0; functions.len()];
    let mut end = 0_i32;
    for number in order {
        starts[*number] = end;
        end += functions[*number].iter().map(bytes_of).sum::<i32>();
    }
    let mut program = Vec::new();
    let mut here = 0;
    for step in order.iter().flat_map(|number| &functions[*number]) {
        match step {
            Step::Instruction(instruction) => program.extend(instruction.to_le_bytes()),
            Step::Call(function) => {
                program.extend((starts[*function] - here).to_le_bytes());
            }
        }
        here += bytes_of(step);
    }
    program
}

fn bytes_of(step: &Step) -> i32 {
    match step {
        Step::Instruction(_) => 2,
        Step::Call(_) => 4,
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
