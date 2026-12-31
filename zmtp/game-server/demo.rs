//! One play on this computer: Ada at home, Bob in a train, and somebody who holds the cable of Ada.

use std::error::Error;
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use crate::game::{line, serve};
use crate::intruder::{Intruder, Play, Reader, Reports, Stage};
use crate::link::{Line, Link};

const PATIENCE: Duration = Duration::from_secs(20);
/// So that a message that is missing is seen at once.
const SHORT_SILENCE: Duration = Duration::from_secs(3);

pub fn play() -> Result<Vec<String>, Box<dyn Error>> {
    let stage = Stage::with_keys_of(&["ada", "bob"])?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let game = listener.local_addr()?;
    let intruder = Intruder::in_front_of(game)?;
    let (report, reports) = Reports::new();
    let line = Line { longest_silence: SHORT_SILENCE, ..line(report) };
    let (keys, game_line) = (stage.keys(), line.clone());
    thread::spawn(move || serve(&game_line, &listener, &keys));

    let mut ada = Walker::new(&line, &intruder.address, stage.key_of("ada"));
    ada.walk_to(0)?;
    let mut bob = line.call(&game.to_string(), &stage.key_of("bob"))?;
    let mut told = vec![format!("bob sees: {}", wait_for(&mut bob, "ada 0 0, bob 0 0")?)];
    let found = if intruder.has_read("bob") { "it is there" } else { "nothing" };
    told.push(format!("somebody holds the cable of ada, and looks for \"bob\": {found}"));
    let play = Play {
        stage: &stage,
        line: &line,
        reports: &reports,
        reader: Reader::Server,
        reported: "ada is gone: ",
        caller: "ada",
    };
    // One step to the east each time, whatever they do to it.
    let mut steps = 1..;
    told.extend(intruder.tries(&play, || ada.walk_to(steps.next().unwrap_or_default()))?);
    let world = wait_for(&mut bob, "ada 4 0, bob 0 0")?;
    told.push(format!("ada called again each time, and made her four steps. bob sees: {world}"));
    Ok(told)
}

/// Each world until this one. It gives the last that was seen, when this one does not come.
fn wait_for(player: &mut Link, expected: &str) -> Result<String, Box<dyn Error>> {
    let started = Instant::now();
    loop {
        let world = player.hear()?.ok_or("the game is over")?.concat();
        let world = String::from_utf8(world)?;
        if world == expected || started.elapsed() > PATIENCE {
            return Ok(world);
        }
    }
}

/// A player who knows where they want to go: they look where they are before each step, and call again when the line ends.
pub struct Walker {
    line: Line,
    address: String,
    key: PathBuf,
    game: Option<Link>,
}

impl Walker {
    pub fn new(line: &Line, address: &str, key: PathBuf) -> Self {
        Self { line: line.clone(), address: address.to_owned(), key, game: None }
    }

    /// To the east, until this place.
    pub fn walk_to(&mut self, goal: i32) -> Result<(), Box<dyn Error>> {
        let started = Instant::now();
        while started.elapsed() < PATIENCE {
            let game = match self.game.take() {
                Some(game) => Ok(game),
                None => self.line.call(&self.address, &self.key),
            };
            let Ok(mut game) = game else { continue };
            let mut asked_at = None;
            while let Ok(Some(world)) = game.hear() {
                let place = place_in(&String::from_utf8(world.concat())?);
                if place == Some(goal) {
                    self.game = Some(game);
                    return Ok(());
                }
                if place.is_some() && place != asked_at {
                    game.say(&[b"east"]).ok(); // the line may be cut: then the next call asks
                    asked_at = place;
                }
            }
        }
        Err("the game does not let us walk".into())
    }
}

/// How far to the east ada is.
fn place_in(world: &str) -> Option<i32> {
    let ada = world.split(", ").find_map(|player| player.strip_prefix("ada "))?;
    ada.split(' ').next()?.parse().ok()
}
