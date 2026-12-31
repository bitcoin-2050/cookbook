//! One play on this computer: the stock, the web site of the shop, and somebody who holds the cable between them.

use std::error::Error;
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use crate::intruder::{Intruder, Play, Reader, Reports, Stage};
use crate::link::Line;
use crate::service::{ask_once, line, serve};
use crate::stock::{Stock, Way};

/// So that a message that is missing is seen at once.
const SHORT_SILENCE: Duration = Duration::from_secs(3);
const MOST_ATTEMPTS: usize = 5;

pub fn play() -> Result<Vec<String>, Box<dyn Error>> {
    let stage = Stage::with_keys_of(&["web"])?;
    let mut stock = Stock::open(&stage.file("stock.txt"))?;
    stock.move_goods(Way::In, "desk", "delivery-1", &["lamp=10", "chair=4"])?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let intruder = Intruder::in_front_of(listener.local_addr()?)?;
    let (report, reports) = Reports::new();
    let line = Line { longest_silence: SHORT_SILENCE, ..line(report) };
    let (keys, stock_line) = (stage.keys(), line.clone());
    thread::spawn(move || serve(&stock_line, &listener, &keys, stock));

    // The site asks again until an answer comes, always with the same number.
    let web_key = stage.key_of("web");
    let ask = |question: &[&str]| -> Result<Result<String, String>, Box<dyn Error>> {
        let attempts = (0..MOST_ATTEMPTS)
            .map(|_| ask_once(&line, &intruder.address, &web_key, question))
            .find(Result::is_ok);
        Ok(attempts.ok_or("no answer came")??)
    };
    let mut told = vec![format!("the site asks for lamps: {}", ask(&["count", "lamp"])??)];
    let found = if intruder.has_read("lamp") { "it is there" } else { "nothing" };
    told.push(format!("somebody holds the cable, and looks for \"lamp\": {found}"));

    let play = Play {
        stage: &stage,
        line: &line,
        reports: &reports,
        reader: Reader::Server,
        reported: "web is gone: ",
        caller: "web",
    };
    let mut answers = Vec::new();
    told.extend(intruder.tries(&play, || {
        let number = format!("order-{}", answers.len() + 1);
        answers.push(ask(&["take", &number, "lamp=1"])??);
        Ok(())
    })?);
    let last = answers.pop().unwrap_or_default();
    told.push(format!("four orders of one lamp, each asked twice: {last}"));
    let other = ask(&["take", "order-1", "lamp=3"])?;
    told.push(format!(
        "the number of the first one, for other goods: {}",
        other.unwrap_or_else(|no| no)
    ));
    Ok(told)
}
