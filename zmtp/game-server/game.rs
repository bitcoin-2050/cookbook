//! A world where everybody sees everybody move, thirty times a second.

#![allow(dead_code, reason = "a player takes a part of it, and the server another")]

use std::collections::BTreeMap;
use std::error::Error;
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use crate::link::{Line, Link, LinkError, Report, Speaker};

const TICK: Duration = Duration::from_millis(33);
pub const MOST_PLAYERS: usize = 1_000;
/// The world of so many players, with the longest names and the longest numbers.
const LARGEST_WORLD_BYTES: usize = 100 * MOST_PLAYERS;
const LONGEST_SILENCE: Duration = Duration::from_secs(15);
/// Nobody plays in the world of five seconds ago.
const LONGEST_DELAY: Duration = Duration::from_secs(5);
/// Somebody whose line was cut stays in the world for so long.
const TIME_TO_COME_BACK: Duration = Duration::from_secs(15);

pub fn line(report: Report) -> Line {
    let (largest_bytes, longest_silence) = (LARGEST_WORLD_BYTES, LONGEST_SILENCE);
    let longest_delay = LONGEST_DELAY;
    Line { purpose: "game-server 1", largest_bytes, longest_silence, longest_delay, report }
}

/// Lets in the players whose key is in the folder, for ever.
pub fn serve(line: &Line, listener: &TcpListener, keys: &Path) -> ! {
    let game = Arc::new(Game::default());
    let ticking = Arc::clone(&game);
    thread::spawn(move || {
        while ticking.tick().is_ok() {
            thread::sleep(TICK);
        }
    });
    line.serve(listener, keys, move |name, link| game.play(name, link))
}

#[derive(Default)]
pub struct Game {
    players: Mutex<Players>,
    /// The number of the last tick, and the world as it was then.
    shown: Mutex<(u64, Arc<str>)>,
    ticked: Condvar,
}

impl Game {
    /// The heart of the game: everybody moves, then everybody sees it.
    fn tick(&self) -> Result<(), LinkError> {
        let mut players = lock(&self.players)?;
        players.by_name.values_mut().for_each(Player::go);
        let lines: Vec<String> = players
            .in_the_world()
            .map(|(name, player)| format!("{name} {} {}", player.x, player.y))
            .collect();
        drop(players);
        let mut shown = lock(&self.shown)?;
        *shown = (shown.0 + 1, lines.join(", ").into());
        self.ticked.notify_all();
        Ok(())
    }

    /// One player, from the moment that they come to the one that they leave.
    fn play(self: &Arc<Self>, name: &str, player: &mut Link) -> Result<(), Box<dyn Error>> {
        let visit = self.join(name, player.speaker())?;
        let game = Arc::clone(self);
        player.speaker().speak(move |player| game.show_to(player))?;
        let ended = self.take_moves(name, player);
        // Without a goodbye, the line was cut: they may be back soon.
        let presence =
            if ended.is_ok() { Presence::Gone } else { Presence::CutOff(Instant::now()) };
        self.leave(name, visit, presence)?;
        ended
    }

    /// Whoever comes back is where they were, and their old line is cut.
    fn join(&self, name: &str, speaker: Speaker) -> Result<u64, Box<dyn Error>> {
        let mut players = lock(&self.players)?;
        let others = players.in_the_world().filter(|(other, _)| other.as_str() != name).count();
        if others >= MOST_PLAYERS {
            return Err(format!("{MOST_PLAYERS} players are here, and that is all").into());
        }
        players.visits += 1;
        let visit = players.visits;
        let player = players.by_name.entry(name.to_owned()).or_insert(Player {
            x: 0,
            y: 0,
            next: None,
            presence: Presence::Gone,
            visit,
        });
        if let Presence::Here(old_line) = &player.presence {
            old_line.cut();
        }
        (player.visit, player.next, player.presence) = (visit, None, Presence::Here(speaker));
        Ok(visit)
    }

    /// A line that was cut ends long after its player is back: then this is no longer about them.
    fn leave(&self, name: &str, visit: u64, presence: Presence) -> Result<(), LinkError> {
        let mut players = lock(&self.players)?;
        if let Some(player) = players.by_name.get_mut(name).filter(|player| player.visit == visit) {
            player.presence = presence;
        }
        Ok(())
    }

    /// Shows the world to one player at each tick. One who reads slowly misses some, and never sees an old one after a new one.
    fn show_to(&self, player: &Speaker) -> Result<(), LinkError> {
        let mut seen = lock(&self.shown)?.0; // the next one has this player in it
        loop {
            let mut shown = lock(&self.shown)?;
            while shown.0 == seen {
                shown = self.ticked.wait(shown).map_err(|_| a_thread_stopped())?;
            }
            seen = shown.0;
            let world = Arc::clone(&shown.1);
            drop(shown); // the others do not wait for this one
            player.say(&[world.as_bytes()])?;
        }
    }

    /// Until the player says goodbye.
    fn take_moves(&self, name: &str, player: &mut Link) -> Result<(), Box<dyn Error>> {
        while let Some(order) = player.hear()? {
            let [direction] = order.as_slice() else {
                return Err("a player can only move".into());
            };
            let direction = str::from_utf8(direction).ok().and_then(Direction::called);
            let direction = direction.ok_or("an unknown direction")?;
            if let Some(player) = lock(&self.players)?.by_name.get_mut(name) {
                player.next = Some(direction);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    North,
    South,
    East,
    West,
}

impl Direction {
    pub fn called(name: &str) -> Option<Self> {
        match name {
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "east" => Some(Self::East),
            "west" => Some(Self::West),
            _ => None,
        }
    }

    fn step(self) -> (i32, i32) {
        match self {
            Self::North => (0, 1),
            Self::South => (0, -1),
            Self::East => (1, 0),
            Self::West => (-1, 0),
        }
    }
}

struct Player {
    x: i32,
    y: i32,
    /// Where to go at the next tick. Whoever sends a thousand moves at once goes one step, as the others do.
    next: Option<Direction>,
    presence: Presence,
    /// Counts the times that somebody came.
    visit: u64,
}

enum Presence {
    Here(Speaker),
    /// At this time.
    CutOff(Instant),
    /// Their place waits for them.
    Gone,
}

impl Player {
    fn go(&mut self) {
        if let Some((east, north)) = self.next.take().map(Direction::step) {
            self.x = self.x.saturating_add(east);
            self.y = self.y.saturating_add(north);
        }
    }

    fn is_in_the_world(&self) -> bool {
        match &self.presence {
            Presence::Here(_) => true,
            Presence::CutOff(when) => when.elapsed() < TIME_TO_COME_BACK,
            Presence::Gone => false,
        }
    }
}

#[derive(Default)]
struct Players {
    by_name: BTreeMap<String, Player>,
    visits: u64,
}

impl Players {
    fn in_the_world(&self) -> impl Iterator<Item = (&String, &Player)> {
        self.by_name.iter().filter(|(_, player)| player.is_in_the_world())
    }
}

fn a_thread_stopped() -> LinkError {
    LinkError::Here("a thread stopped".to_owned())
}

fn lock<Shared>(shared: &Mutex<Shared>) -> Result<MutexGuard<'_, Shared>, LinkError> {
    shared.lock().map_err(|_| a_thread_stopped())
}
