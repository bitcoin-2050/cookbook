//! One play on this computer: an office, a shop in the north, and somebody who holds the cable between them.

use std::error::Error;
use std::net::TcpListener;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use crate::intruder::{Intruder, Play, Reader, Reports, Stage};
use crate::link::Line;
use crate::office::{line, serve};
use crate::shop::Copy;
use crate::whole_file::write_whole;

const PATIENCE: Duration = Duration::from_secs(20);
/// So that a message that is missing is seen at once.
const SHORT_SILENCE: Duration = Duration::from_secs(3);
/// Before the reason why the line of the shop ended.
const ENDED: &str = "the shop: ";

pub fn play() -> Result<Vec<String>, Box<dyn Error>> {
    let stage = Stage::with_keys_of(&["north"])?;
    let file = stage.file("prices.csv");
    write_whole(&file, b"garden chair,40\nlamp,12.50\n")?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let intruder = Intruder::in_front_of(listener.local_addr()?)?;
    let (report, reports) = Reports::new();
    let line = Line { longest_silence: SHORT_SILENCE, ..line(report) };
    let (keys, office_file, office_line) = (stage.keys(), file.clone(), line.clone());
    thread::spawn(move || serve(&office_line, &listener, &keys, &office_file).map_err(|_| ()));

    let (sender, shown) = channel();
    let (address, key, shop_line) = (intruder.address.clone(), stage.key_of("north"), line.clone());
    thread::spawn(move || {
        let mut copy = Copy::default();
        // Until the play is over.
        while key.exists() {
            let ended = copy.follow(&shop_line, &address, &key, |copy| {
                let prices = copy.prices.iter().map(|(name, price)| format!("{name} {price}"));
                Ok(sender.send(prices.collect::<Vec<_>>().join(", "))?)
            });
            if let Err(error) = ended {
                (shop_line.report)(format!("{ENDED}{error}"));
            }
        }
    });

    let mut told = vec![format!("the shop has: {}", shown.recv_timeout(PATIENCE)?)];
    let found = if intruder.has_read("12.50") { "it is there" } else { "nothing" };
    told.push(format!("somebody holds the cable, and looks for \"12.50\": {found}"));
    let play = Play {
        stage: &stage,
        line: &line,
        reports: &reports,
        reader: Reader::Caller,
        reported: ENDED,
        caller: "north",
    };
    let mut prices = ["11.90", "11.50", "10.90", "9.90"].into_iter();
    told.extend(intruder.tries(&play, || {
        let price = prices.next().unwrap_or_default();
        Ok(write_whole(&file, format!("garden chair,40\nlamp,{price}\n").as_bytes())?)
    })?);
    let mut table = shown.recv_timeout(PATIENCE)?;
    while !table.ends_with("9.90") {
        table = shown.recv_timeout(PATIENCE)?;
    }
    told.push(format!("the shop called again each time, and has: {table}"));
    Ok(told)
}
