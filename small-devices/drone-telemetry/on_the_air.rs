//! A flight by true radio: the drone is a board, the ground is your computer with a radio dongle, and the stranger has the same dongle.

use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::board::{Board, Dongle};
use crate::cable::Kind;
use crate::command::Told;
use crate::device::Order;
use crate::on_a_board::{DICTIONARY, at};
use crate::sealed::{ADDED_BYTES, number_of};
use crate::simulated::pairing_key;
use crate::station::{Ground, Received};
use crate::{BETWEEN_TWO_MESSAGES, DRONE, messages_of_a_flight, paired, take_off};

const MESSAGES: usize = 200;
/// Packets are lost: what is said once may have to be said again.
const MOST_TRIES: usize = 30;
/// An order is never longer than that, and a message of the drone always is.
const LONGEST_ORDER_BYTES: usize = 1 + ADDED_BYTES + 5;

/// The computer of the ground.
struct Station {
    ground: Ground,
    opened: Vec<Vec<u8>>,
    refused: Vec<String>,
    /// Sent after each message of the drone, until it is heard.
    order: Option<Vec<u8>>,
    /// The clock of the ground, and that of the autopilot, which the computer plays too.
    now: Duration,
    next_go_on: Duration,
}

impl Station {
    fn hears(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        match self.ground.receive(packet, self.now) {
            Ok(Received::Call { answer } | Received::First { answer, .. }) => Some(answer),
            Ok(Received::Message(message)) => {
                self.opened.push(message);
                self.order.clone().or_else(|| self.go_on())
            }
            Err(refusal) => {
                self.refused.push(refusal.to_string());
                None
            }
        }
    }
}

impl Station {
    /// Every second. The first one may be lost, and the drone waits for it to take off.
    fn go_on(&mut self) -> Option<Vec<u8>> {
        if self.now < self.next_go_on {
            return None;
        }
        self.next_go_on = self.now + Duration::from_secs(1);
        self.ground.order(DRONE, Order::GoOn, self.now).ok()
    }
}

/// Somebody beside the field.
#[derive(Default)]
struct Stranger {
    recorded: Vec<Vec<u8>>,
    /// Sent after the next message of the drone.
    says: Option<Vec<u8>>,
}

impl Stranger {
    fn hears(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        self.recorded.push(packet.to_vec());
        if packet.len() <= LONGEST_ORDER_BYTES { None } else { self.says.take() }
    }
}

/// The three ports: the drone, the dongle of the ground, that of the stranger.
pub fn fly(ports: [&str; 3]) -> Told {
    let key = pairing_key()?;
    let [drone, ground, stranger] = ports;
    let mut drone = Board::plug(drone)?;
    let (mut ground_radio, mut stranger_radio) = (Dongle::plug(ground)?, Dongle::plug(stranger)?);
    drone.pair(&key)?;
    let mut ground = Ground::new(DICTIONARY)?;
    ground.pair(DRONE, key);
    let station = Mutex::new(Station {
        ground,
        opened: Vec::new(),
        refused: Vec::new(),
        order: None,
        now: Duration::ZERO,
        next_go_on: Duration::from_secs(1),
    });
    let stranger = Mutex::new(Stranger::default());
    let is_over = AtomicBool::new(false);
    thread::scope(|threads| {
        threads.spawn(|| {
            let heard = ground_radio.listen(&is_over, |packet| lock(&station).hears(packet));
            heard.map_err(|error| error.to_string())
        });
        threads.spawn(|| {
            let heard = stranger_radio.listen(&is_over, |packet| lock(&stranger).hears(packet));
            heard.map_err(|error| error.to_string())
        });
        let told = flight(&mut drone, &station, &stranger);
        is_over.store(true, Ordering::Relaxed);
        told
    })
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn flight(drone: &mut Board, station: &Mutex<Station>, stranger: &Mutex<Stranger>) -> Told {
    let calls = until("answered", || said_by(drone.ask(Kind::Do, b"", |_| None)?))?;
    until("ready", || says(drone, station, b"{}"))?;
    let mut told = vec![format!("the drone called {calls} times, and is ready")];

    let messages = messages_of_a_flight(2, MESSAGES);
    let (before, lost_before) = {
        let station = lock(station);
        (station.opened.len(), station.ground.lost(DRONE) as usize)
    };
    for message in &messages {
        says(drone, station, message.as_bytes())?;
    }
    let (opened, lost) = {
        let station = lock(station);
        (station.opened[before..].to_vec(), station.ground.lost(DRONE) as usize - lost_before)
    };
    let mut said = messages.iter().map(String::as_bytes);
    if !opened.iter().all(|message| said.any(|said| said == message)) {
        return Err("the ground opened something that the drone did not say".into());
    }
    told.push(format!("{MESSAGES} messages by radio: {} opened, {lost} lost", opened.len()));

    let recorded = lock(stranger).recorded.clone();
    let mut other = Ground::new(DICTIONARY)?; // like the true one, with another key
    other.pair(DRONE, pairing_key()?);
    let read =
        recorded.iter().filter(|packet| other.receive(packet, Duration::ZERO).is_ok()).count();
    told.push(format!("a stranger recorded {} packets, and reads {read}", recorded.len()));

    give(&mut lock(station), Order::ReturnHome)?;
    until("obeyed, ReturnHome", || says(drone, station, b"{}"))?;
    lock(station).order = None;
    told.push("the ground says to return home: obeyed, ReturnHome".to_owned());

    let is_an_order = |packet: &&Vec<u8>| packet.len() == LONGEST_ORDER_BYTES;
    let recorded = lock(stranger).recorded.iter().rfind(is_an_order).cloned();
    let true_order = recorded.ok_or("the stranger did not hear the order")?;
    // With its own number, a changed order is one that came already: the stranger gives it the next one.
    let changed = with_number(&true_order, number_of(&true_order[1..]).unwrap_or(0) + 1);
    for (what, packet) in
        [("makes a new order of this one", changed), ("sends the true order again", true_order)]
    {
        told.push(format!("a stranger {what}: {}", answer_to(drone, station, stranger, &packet)?));
    }

    let (mut other_drone, mut other) = paired(&pairing_key()?)?;
    take_off(&mut other_drone, &mut other, Duration::ZERO)?;
    let false_message = other_drone.say(messages[0].as_bytes());
    let false_message = false_message.map_err(|_| "the stranger cannot speak")?;
    // Everybody hears the numbers of the true drone.
    let false_message = with_number(&false_message, last_number(&lock(stranger).recorded) + 5);
    lock(station).refused.clear();
    for _ in 0..MOST_TRIES {
        lock(stranger).says = Some(false_message.clone());
        says(drone, station, b"{}")?;
        if let Some(refusal) = lock(station).refused.first() {
            told.push(format!("a stranger speaks in the place of the drone: refused, {refusal}"));
            return Ok(told);
        }
    }
    Err("the ground did not hear the stranger".into())
}

fn give(station: &mut Station, order: Order) -> Result<(), Box<dyn Error>> {
    station.order = Some(station.ground.order(DRONE, order, station.now)?);
    Ok(())
}

/// The autopilot says something, a tenth of a second after the last time. Gives what the drone did with what it heard then.
fn says(
    drone: &mut Board,
    station: &Mutex<Station>,
    message: &[u8],
) -> Result<String, Box<dyn Error>> {
    let now = {
        let mut station = lock(station);
        station.now += BETWEEN_TWO_MESSAGES;
        station.now
    };
    said_by(drone.ask(Kind::Measure, &at(now, message), |_| None)?)
}

fn said_by(answer: Vec<u8>) -> Result<String, Box<dyn Error>> {
    Ok(String::from_utf8(answer)?)
}

/// Does this again until the drone says that, and gives how many times it took.
fn until(
    wanted: &str,
    mut act: impl FnMut() -> Result<String, Box<dyn Error>>,
) -> Result<usize, Box<dyn Error>> {
    for tries in 1..=MOST_TRIES {
        if act()?.lines().any(|line| line == wanted) {
            return Ok(tries);
        }
    }
    Err(format!("the drone never said: {wanted}").into())
}

/// The stranger sends this after a message of the drone, until the drone hears it, and says what it did.
fn answer_to(
    drone: &mut Board,
    station: &Mutex<Station>,
    stranger: &Mutex<Stranger>,
    packet: &[u8],
) -> Result<String, Box<dyn Error>> {
    for _ in 0..MOST_TRIES {
        lock(stranger).says = Some(packet.to_vec());
        let said = says(drone, station, b"{}")?;
        if !said.is_empty() {
            return Ok(said);
        }
    }
    Err("the drone did not hear the stranger".into())
}

/// Of the last message that the drone said, as everybody hears it.
fn last_number(recorded: &[Vec<u8>]) -> u32 {
    let last = recorded.iter().rfind(|packet| packet.len() > LONGEST_ORDER_BYTES);
    last.and_then(|packet| number_of(&packet[1..]).ok()).unwrap_or(0)
}

fn with_number(packet: &[u8], number: u32) -> Vec<u8> {
    let mut changed = packet.to_vec();
    changed[1..5].copy_from_slice(&number.to_be_bytes());
    changed
}
