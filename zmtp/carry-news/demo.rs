//! One play on this computer: a shop that publishes its orders, a workshop that listens, and somebody who holds the cable between them.

use std::error::Error;
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::carry::{Followed, give, line, take};
use crate::intruder::{Intruder, Play, Reader, Reports, Stage};
use crate::link::Line;
use crate::publisher::{LARGEST_MESSAGE_BYTES, Publisher};
use crate::subscriber::{LONGEST_SILENCE, Subscriber};

const PATIENCE: Duration = Duration::from_secs(20);
/// So that a message that is missing is seen at once.
const SHORT_SILENCE: Duration = Duration::from_secs(3);
/// Before the reason why the line of the workshop ended.
const ENDED: &str = "the workshop: ";

pub fn play() -> Result<Vec<String>, Box<dyn Error>> {
    let stage = Stage::with_keys_of(&["workshop"])?;
    let (report, reports) = Reports::new();
    let line = Line { longest_silence: SHORT_SILENCE, ..line(report) };

    // In the shop: a publisher, and `give` beside it.
    let [shop_door, carry_door, workshop_door] = doors()?;
    let (shop_address, carry_address) = (shop_door.local_addr()?, carry_door.local_addr()?);
    let shop = Publisher::open(shop_door);
    let (shop_line, keys) = (line.clone(), stage.keys());
    thread::spawn(move || {
        give(&shop_line, &carry_door, &keys, &shop_address.to_string()).map_err(|_| ())
    });

    // In the workshop: `take`, and a program that listens there as if the shop were on its own machine.
    let intruder = Intruder::in_front_of(carry_address)?;
    let workshop_address = workshop_door.local_addr()?.to_string();
    let workshop = Publisher::open_as(workshop_door, b"");
    let mut listener =
        Subscriber::call(&workshop_address, &["orders"], LARGEST_MESSAGE_BYTES, LONGEST_SILENCE)?;
    let (own_line, address) = (line.clone(), intruder.address.clone());
    let key = stage.key_of("workshop");
    thread::spawn(move || {
        let mut followed = Followed::default();
        // Until the play is over.
        while key.exists() {
            if let Err(error) = take(&own_line, &address, &key, "", &mut followed, &workshop) {
                (own_line.report)(format!("{ENDED}{error}"));
            }
        }
    });
    let (sender, heard) = channel();
    thread::spawn(move || {
        while let Ok(Some(message)) = listener.next_message() {
            sender.send(message.text()).unwrap_or_default(); // the play may be over
        }
    });

    let first = until_it_comes(&shop, "two lamps", &heard)?;
    let mut told = vec![format!("the workshop hears {first}")];
    let found = if intruder.has_read("lamps") { "it is there" } else { "nothing" };
    told.push(format!("somebody holds the cable, and looks for \"lamps\": {found}"));
    let play = Play {
        stage: &stage,
        line: &line,
        reports: &reports,
        reader: Reader::Caller,
        reported: ENDED,
        caller: "workshop",
    };
    let mut orders = ["one chair", "a table", "a bed", "a sofa"].into_iter();
    told.extend(intruder.tries(&play, || {
        shop.publish("orders", orders.next().unwrap_or_default().as_bytes())?;
        Ok(())
    })?);
    let mut later = Vec::new();
    while later.len() < 4 {
        let message = heard.recv_timeout(PATIENCE)?;
        later.extend(Some(message).filter(|message| *message != first));
    }
    told.push(format!("the workshop called again each time, and hears {}", later.join(", ")));
    Ok(told)
}

/// The workshop hears what is said from the moment that it comes: until then, the shop says it again.
pub fn until_it_comes(
    shop: &Publisher,
    body: &str,
    heard: &Receiver<String>,
) -> Result<String, Box<dyn Error>> {
    let started = Instant::now();
    while started.elapsed() < PATIENCE {
        shop.publish("orders", body.as_bytes())?;
        if let Ok(message) = heard.recv_timeout(Duration::from_millis(20)) {
            return Ok(message);
        }
    }
    Err("the workshop does not come".into())
}

fn doors() -> Result<[TcpListener; 3], std::io::Error> {
    let door = || TcpListener::bind("127.0.0.1:0");
    Ok([door()?, door()?, door()?])
}
