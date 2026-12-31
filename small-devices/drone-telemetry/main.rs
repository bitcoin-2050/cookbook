//! Speaks with a drone over a slow radio that loses packets, and that strangers hear too.
//!
//! `drone-telemetry`: a flight of one minute, and a stranger who tries to take the drone
//! `drone-telemetry learn <messages> <version> <dictionary>`: the dictionary of your drone, from a file of earlier messages, one a line
//! `drone-telemetry air <port> <port> <port>`: by true radio, with three boards: the drone, the ground, and the stranger
//! `drone-telemetry board <port>`: the same flight, with the drone on a board at the end of a cable

extern crate alloc;

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::num::NonZeroU8;
use std::process::ExitCode;
use std::time::Duration;

#[path = "../shared/board.rs"]
mod board;
#[path = "../shared/cable.rs"]
mod cable;
#[path = "../shared/command.rs"]
mod command;
mod device;
/// For your ground station: `read_key` gives the pairing key that `device-keys` made.
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
mod on_a_board;
mod on_the_air;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/session.rs"]
mod session;
#[path = "../shared/simulated.rs"]
mod simulated;
mod station;

use bitcoin2050_zstd::EncoderOptions;
use command::{Told, counted, run};
use device::{Drone, Heard, Ignored, Order};
use sealed::{Archive, Nowhere, PairingKey, Sealer};
use session::{NotSaid, Random};
use simulated::{Simulated, pairing_key, random_bytes};
use station::{Ground, Received, learn};

const MESSAGES_PER_SECOND: usize = 10;
const FLIGHT_MESSAGES: usize = 60 * MESSAGES_PER_SECOND;
const BETWEEN_TWO_MESSAGES: Duration = Duration::from_millis(100);
/// The radio, for everybody on its channel. On a serial port, a byte takes ten bits: one in front of it, and one behind.
const RADIO_BITS_PER_SECOND: usize = 57_600;
const BITS_PER_BYTE: usize = 10;
const LOST_PERCENT: i32 = 5;
const DRONE: u8 = 1;
/// From how many messages a dictionary is learned.
const ENOUGH_MESSAGES: usize = 1_000;

fn main() -> ExitCode {
    run(|words| {
        match words {
        [] => fly(),
        ["learn", messages, version, dictionary] => {
            let version = version.parse().map_err(|_| "a version goes from 1 to 255")?;
            learn_from_file(messages, version, dictionary)
        }
        ["air", drone, ground, stranger] => on_the_air::fly([drone, ground, stranger]),
        ["board", port] => on_a_board::fly(port),
        _ => Err("usage: drone-telemetry [learn <messages> <version> <dictionary> | board <port> | air <port> <port> <port>]"
            .into()),
    }
    })
}

fn learn_from_file(messages: &str, version: NonZeroU8, dictionary: &str) -> Told {
    let text = fs::read(messages).map_err(|error| format!("{messages}: {error}"))?;
    let lines: Vec<&[u8]> = text.split(|byte| *byte == b'\n').map(<[u8]>::trim_ascii_end).collect();
    let learned = learn(&lines, version).map_err(|error| format!("{messages}: {error}"))?;
    // Never over another one: drones may hold it, and the ground needs the same to hear them.
    let file = OpenOptions::new().write(true).create_new(true).open(dictionary);
    file.and_then(|mut file| file.write_all(&learned)).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => {
            format!(
                "{dictionary}: there is one already, that your drones may hold: give another name"
            )
        }
        _ => format!("{dictionary}: {error}"),
    })?;
    let count = lines.iter().filter(|line| !line.is_empty()).count();
    let length = learned.len();
    let mut told = vec![format!(
        "{dictionary}: {length} bytes, version {version}, from {}",
        counted(count, "message")
    )];
    if count < ENOUGH_MESSAGES {
        told.push(format!(
            "it is little: {ENOUGH_MESSAGES} messages or more teach it what comes back"
        ));
    }
    Ok(told)
}

/// A drone and its ground station, that received the same key by cable.
fn paired(key: &PairingKey) -> Result<(Drone, Ground), Box<dyn Error>> {
    let earlier = messages_of_a_flight(1, 2_000);
    let earlier: Vec<&[u8]> = earlier.iter().map(String::as_bytes).collect();
    let dictionary = learn(&earlier, NonZeroU8::MIN)?;
    let mut ground = Ground::new(&dictionary)?;
    ground.pair(DRONE, key.clone());
    Ok((Drone::new(DRONE, key.clone(), &dictionary)?, ground))
}

/// On the grass: the drone calls, the ground answers, and both have the key of this flight.
fn take_off(drone: &mut Drone, ground: &mut Ground, now: Duration) -> Result<(), Box<dyn Error>> {
    let random =
        Random::new(random_bytes()?).map_err(|_| "no random bytes: the drone stays down")?;
    let call = drone.call(random).ok_or("the drone cannot call")?;
    let Received::Call { answer } = ground.receive(&call, now)? else {
        return Err("the ground took a call for a message".into());
    };
    expect(&drone.hear(&answer, now), &Ok(Heard::Answered))?;
    // The ground answers to an old call too, that somebody sends again. The first message shows that this one is true, and the drone waits
    // for the word of the ground: from there on, both have the same key.
    let first = drone.say(b"{\"mode\":\"READY\"}").map_err(explained)?;
    let Received::First { answer, .. } = ground.receive(&first, now)? else {
        return Err("the ground did not wait for this drone".into());
    };
    expect(&drone.hear(&answer, now), &Ok(Heard::Ready))
}

fn expect(
    heard: &Result<Heard, Ignored>,
    wanted: &Result<Heard, Ignored>,
) -> Result<(), Box<dyn Error>> {
    if heard == wanted {
        return Ok(());
    }
    Err(format!("the drone stays down: {}", told_of(heard)).into())
}

/// Gives what happened, one line for each step.
fn fly() -> Told {
    let (mut drone, mut ground) = paired(&pairing_key()?)?;
    let mut now = Duration::ZERO;
    take_off(&mut drone, &mut ground, now)?;
    let mut radio = Simulated::new(3);
    let (mut opened, mut message_bytes) = (0, 0);
    let mut recorded = Vec::new(); // by a stranger, beside the field
    let messages = messages_of_a_flight(2, FLIGHT_MESSAGES);
    for message in &messages {
        now += BETWEEN_TWO_MESSAGES;
        let packet = drone.say(message.as_bytes()).map_err(explained)?;
        recorded.push(packet.clone());
        message_bytes += message.len();
        if radio.below(100) < LOST_PERCENT {
            continue; // a hill, a tree, another drone: this packet never comes
        }
        if ground.receive(&packet, now)? != Received::Message(message.as_bytes().to_vec()) {
            return Err("the ground opened another message".into());
        }
        opened += 1;
    }

    let message = message_bytes / messages.len();
    let packet = recorded.concat().len() / messages.len();
    let mut told = vec![
        format!("a message: {message} bytes of JSON, {packet} on the radio, sealed"),
        format!("a radio of {RADIO_BITS_PER_SECOND} bits a second: {} drones", drones_for(message)),
        format!("the same radio, with these packets: {} drones", drones_for(packet)),
        format!("{} messages: {opened} opened, {} lost", messages.len(), ground.lost(DRONE)),
    ];
    told.push(String::new());
    told.extend(a_stranger_tries(&mut drone, &mut ground, &mut now, &mut recorded)?);
    told.push(String::new());
    told.extend(the_drone_falls(&mut drone, &mut ground, now, &recorded)?);
    Ok(told)
}

/// Somebody beside the field, with the same radio, who hears everything and knows this program. They do not have the key.
fn a_stranger_tries(
    drone: &mut Drone,
    ground: &mut Ground,
    now: &mut Duration,
    recorded: &mut Vec<Vec<u8>>,
) -> Told {
    let mut told = Vec::new();
    let (mut other_drone, mut stranger) = paired(&pairing_key()?)?;
    take_off(&mut other_drone, &mut stranger, *now)?;

    let heard = drone.say(b"{\"lat\":48.8566,\"lon\":2.3522}").map_err(explained)?;
    ground.receive(&heard, *now)?;
    recorded.push(heard.clone());
    let reads = if stranger.receive(&heard, *now).is_ok() { "the message" } else { "nothing" };
    told.push(format!("a stranger listens, and reads {reads}"));

    let true_order = ground.order(DRONE, Order::ReturnHome, *now)?;
    let mut changed = true_order.clone();
    changed[7] ^= 1;
    told.push(format!("a stranger changes an order: {}", told_of(&drone.hear(&changed, *now))));
    let heard = drone.hear(&true_order, *now);
    told.push(format!("the ground says to return home: {}", told_of(&heard)));
    let heard = drone.hear(&true_order, *now);
    told.push(format!("a stranger sends it again: {}", told_of(&heard)));
    for _ in 0..3 {
        stranger.order(DRONE, Order::Hold, *now)?;
    }
    let false_order = stranger.order(DRONE, Order::Land, *now)?;
    told.push(format!("a stranger says to land: {}", told_of(&drone.hear(&false_order, *now))));

    // The stranger drowns the radio in noise, keeps the order that the drone did not hear, and lets it go ten seconds later.
    let kept_back = ground.order(DRONE, Order::Land, *now)?;
    for _ in 0..10 * MESSAGES_PER_SECOND {
        *now += BETWEEN_TWO_MESSAGES;
        recorded.push(drone.say(b"{}").map_err(explained)?);
    }
    told.push(format!(
        "they keep back a true order, and let it go ten seconds later: {}",
        told_of(&drone.hear(&kept_back, *now))
    ));
    let order = ground.order(DRONE, Order::ReturnHome, *now)?;
    told.push(format!(
        "the ground heard nothing for ten seconds, and says to return home: {}",
        told_of(&drone.hear(&order, *now))
    ));
    Ok(told)
}

/// The drone falls. The stranger recorded the whole flight, finds it, and reads all that its memory holds.
fn the_drone_falls(
    drone: &mut Drone,
    ground: &mut Ground,
    now: Duration,
    recorded: &[Vec<u8>],
) -> Told {
    let memory = drone.memory().ok_or("the drone did not fly")?.clone();
    let mut thief = Archive::new(memory.clone());
    let opened: Vec<bool> =
        recorded.iter().map(|packet| thief.open(&packet[1..]).is_ok()).collect();
    let before = opened.iter().take_while(|is_opened| !**is_opened).count();
    if !opened[before..].iter().all(|is_opened| *is_opened) {
        return Err("a message that is not of the last key was opened".into());
    }
    let mut told = vec![format!(
        "the drone falls, and a stranger reads its memory: of the {} messages recorded, they open the last {}",
        recorded.len(),
        recorded.len() - before
    )];

    // They go on with what they found, as the drone would.
    let mut stolen = Sealer::new(memory, Nowhere);
    let mut false_message = || -> Result<Vec<u8>, Box<dyn Error>> {
        let packed = bitcoin2050_zstd::compress(b"{\"lat\":0}", &EncoderOptions::default());
        Ok([&[DRONE], stolen.seal(&packed[4..])?.as_slice()].concat())
    };
    let said = |ground: &mut Ground, packet: &[u8]| match ground.receive(packet, now) {
        Ok(_) => "the ground believes it".to_owned(),
        Err(refusal) => format!("refused, {refusal}"),
    };
    told.push(format!("the stranger speaks in its place: {}", said(ground, &false_message()?)));
    ground.forget(DRONE);
    told.push(format!("the ground forgets this drone: {}", said(ground, &false_message()?)));
    Ok(told)
}

fn told_of(heard: &Result<Heard, Ignored>) -> String {
    match heard {
        Ok(Heard::Answered) => "answered".to_owned(),
        Ok(Heard::Ready) => "ready".to_owned(),
        Ok(Heard::Order(order)) => format!("obeyed, {order:?}"),
        Err(Ignored::Refused(refusal)) => format!("refused, {refusal}"),
        Err(Ignored::TooLate) => "refused, too late".to_owned(),
        Err(Ignored::ForAnotherDrone) => "for another drone".to_owned(),
        Err(Ignored::Unknown) => "an order that this drone does not know".to_owned(),
    }
}

fn explained(reason: NotSaid) -> &'static str {
    match reason {
        NotSaid::NoSession => "the ground did not answer yet",
        NotSaid::KeyWornOut => "too many messages in one flight",
    }
}

/// How many drones fit on one radio, when each sends messages of this size.
fn drones_for(message_bytes: usize) -> usize {
    RADIO_BITS_PER_SECOND / (BITS_PER_BYTE * message_bytes * MESSAGES_PER_SECOND)
}

/// A drone that turns around a field: the position, the angles in degrees, the speeds in m/s, the battery in volts and amperes.
fn messages_of_a_flight(seed: u64, count: usize) -> Vec<String> {
    let mut noise = Simulated::new(seed);
    let (mut latitude, mut longitude, mut altitude) = (48.856_6, 2.352_2, 50.0);
    let mut messages = Vec::with_capacity(count);
    for number in 0..count {
        let mut hundredths = |width| f64::from(noise.noise(width)) / 100.0;
        let seconds = number as f64 / MESSAGES_PER_SECOND as f64;
        let north = 5.0 * (seconds / 9.0).cos() + hundredths(4);
        let east = 5.0 * (seconds / 9.0).sin() + hundredths(4);
        latitude += north / 1_113_200.0;
        longitude += east / 732_500.0;
        altitude += hundredths(3);
        messages.push(format!(
            "{{\"t\":{},\"lat\":{latitude:.7},\"lon\":{longitude:.7},\"alt\":{altitude:.2},\"roll\":{:.2},\"pitch\":{:.2},\
             \"yaw\":{:.2},\"vn\":{north:.2},\"ve\":{east:.2},\"vd\":{:.2},\"volt\":{:.3},\"amp\":{:.2},\"mode\":\"AUTO\"}}",
            number * 100,
            hundredths(40),
            hundredths(40),
            (seconds * 6.0) % 360.0,
            hundredths(5),
            15.8 - seconds / 400.0 + hundredths(1),
            12.0 + hundredths(30),
        ));
    }
    messages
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
#[path = "../shared/sealed_tests.rs"]
mod sealed_tests;
#[cfg(test)]
mod tests;
