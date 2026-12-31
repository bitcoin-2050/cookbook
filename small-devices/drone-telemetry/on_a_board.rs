//! The flight of `main.rs`, with the drone on a board at the end of a cable, and the stranger beside the field.

use std::error::Error;
use std::time::Duration;

use crate::board::Board;
use crate::cable::Kind;
use crate::command::Told;
use crate::device::Order;
use crate::simulated::{Simulated, pairing_key};
use crate::station::{Ground, Received};
use crate::{BETWEEN_TWO_MESSAGES, DRONE, FLIGHT_MESSAGES, LOST_PERCENT, messages_of_a_flight};

/// The file that the program of the board holds too.
pub const DICTIONARY: &[u8] = include_bytes!("flight.dictionary");

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn fly(port: &str) -> Told {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let mut ground = Ground::new(DICTIONARY)?;
    ground.pair(DRONE, key);
    let mut now = Duration::ZERO;
    let before = board.ask(Kind::Measure, &at(now, b"{}"), |_| None)?;
    let mut told = vec![format!("before the call: {}", String::from_utf8(before)?)];
    take_off(&mut board, &mut ground)?;

    let mut radio = Simulated::new(3);
    let (mut opened, mut message_bytes, mut packet_bytes) = (0, 0, 0);
    let messages = messages_of_a_flight(2, FLIGHT_MESSAGES);
    for message in &messages {
        now += BETWEEN_TWO_MESSAGES;
        let packet = says(&mut board, Kind::Measure, &at(now, message.as_bytes()))?;
        message_bytes += message.len();
        packet_bytes += packet.len();
        if radio.below(100) < LOST_PERCENT {
            continue;
        }
        if ground.receive(&packet, now)? != Received::Message(message.as_bytes().to_vec()) {
            return Err("the ground opened another message".into());
        }
        opened += 1;
    }
    let (message, packet) = (message_bytes / messages.len(), packet_bytes / messages.len());
    told.push(format!("a message: {message} bytes of JSON, {packet} on the radio, sealed"));
    told.push(format!("{} messages: {opened} opened, {} lost", messages.len(), ground.lost(DRONE)));

    let mut hears = |packet: &[u8]| -> Result<String, Box<dyn Error>> {
        Ok(String::from_utf8(board.ask(Kind::Radio, packet, |_| None)?)?)
    };
    let order = ground.order(DRONE, Order::ReturnHome, now)?;
    let mut changed = order.clone();
    changed[7] ^= 1;
    told.push(format!("a stranger changes an order: {}", hears(&changed)?));
    told.push(format!("the ground says to return home: {}", hears(&order)?));
    told.push(format!("a stranger sends it again: {}", hears(&order)?));
    let kept_back = ground.order(DRONE, Order::Land, now)?;
    for _ in 0..100 {
        now += BETWEEN_TWO_MESSAGES;
        says(&mut board, Kind::Measure, &at(now, b"{}"))?;
    }
    let late = board.ask(Kind::Radio, &kept_back, |_| None)?;
    told.push(format!("an order kept back for ten seconds: {}", String::from_utf8(late)?));
    Ok(told)
}

fn take_off(board: &mut Board, ground: &mut Ground) -> Result<(), Box<dyn Error>> {
    let call = says(board, Kind::Do, b"")?;
    let Received::Call { answer } = ground.receive(&call, Duration::ZERO)? else {
        return Err("the ground took a call for a message".into());
    };
    hears(board, &answer, "answered")?;
    // With its first message, the ground knows that this flight is the true one, and says so.
    let first = says(board, Kind::Measure, &at(Duration::ZERO, b"{\"mode\":\"READY\"}"))?;
    let Received::First { answer, .. } = ground.receive(&first, Duration::ZERO)? else {
        return Err("the ground did not wait for this drone".into());
    };
    hears(board, &answer, "ready")
}

fn hears(board: &mut Board, packet: &[u8], wanted: &str) -> Result<(), Box<dyn Error>> {
    let heard = String::from_utf8(board.ask(Kind::Radio, packet, |_| None)?)?;
    if heard == wanted { Ok(()) } else { Err(format!("the drone stays down: {heard}").into()) }
}

/// A message of the autopilot, behind the time of its clock.
pub fn at(now: Duration, message: &[u8]) -> Vec<u8> {
    [&(now.as_millis() as u32).to_be_bytes(), message].concat()
}

/// The packet that the drone gives to its radio.
fn says(board: &mut Board, kind: Kind, content: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut packet = None;
    board.ask(kind, content, |said| {
        packet = Some(said.to_vec());
        None
    })?;
    Ok(packet.ok_or("the drone says nothing by radio")?)
}
