//! A ship with five computers, days without a network, a fire, two hours at the quay, and those who would rather that a night had
//! not been.

use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;

use bitcoin2050_private_line::{Caller, Person};

use crate::attacker::Attack;
use crate::bad_line::line_that_is_cut_after;
use crate::office::{Office, is_read};
use crate::quay::{PURPOSE, Taken, Voyage, answer_the_port};
use crate::ship::Ship;
use crate::signed_pages::{Seal, page_file};
use crate::stage::Stage;
use crate::workshop::Workshop;
use crate::{checked_in_words, count_watches, mended_in_words, taken_in_words};

pub const SHIP: &str = "swallow";
pub const COMPUTERS: [&str; 5] = ["bridge", "engine", "cargo", "mess", "lifeboat"];
const HOURS_IN_A_WATCH: u64 = 4;
const WATCHES: u64 = 12;
const NIGHT: u64 = 7;
const BYTES_BEFORE_THE_CUT: u64 = 200_000;

/// What the instruments said during a watch: a line for each hold, every minute.
pub fn lines_of(watch: u64) -> String {
    let line = |minute: u64| {
        let hour = watch * HOURS_IN_A_WATCH + minute / 60;
        let holds = (1..=5).map(move |hold| {
            let tenths = 180 + (minute * hold * 7 + watch) % 9;
            format!("{hour:03}:{:02} hold {hold} -{}.{} C\n", minute % 60, tenths / 10, tenths % 10)
        });
        holds.collect::<String>()
    };
    (0..HOURS_IN_A_WATCH * 60).map(line).collect()
}

/// The ship, with the key that signs, and the folders of its computers.
pub struct Voyager {
    pub workshop: Workshop,
    pub ship: Ship,
    pub seals: Vec<Seal>,
}

impl Voyager {
    pub fn sail(watches: u64) -> Result<Self, String> {
        let workshop = Workshop::open("ship-to-port")?;
        let folders: Vec<PathBuf> = COMPUTERS.iter().map(|name| workshop.stage.at(name)).collect();
        for folder in &folders {
            fs::create_dir(folder).map_err(|error| error.to_string())?;
        }
        let ship = Ship::new(SHIP, folders)?;
        let mut voyager = Self { workshop, ship, seals: Vec::new() };
        for watch in 1..=watches {
            voyager.watch(&lines_of(watch))?;
        }
        Ok(voyager)
    }

    /// Ends a watch, and gives how many computers have it.
    pub fn watch(&mut self, lines: &str) -> Result<usize, String> {
        let (_, seal, copies) = self.ship.end_watch(lines.as_bytes(), &self.workshop.key)?;
        self.seals.push(seal);
        Ok(copies)
    }

    pub fn at(&self, computer: &str) -> PathBuf {
        self.workshop.stage.at(computer)
    }

    pub fn copy_of(&self, computer: &str, watch: u64) -> PathBuf {
        page_file(&self.at(computer), watch)
    }

    /// One computer answers at the quay, for a port that it knows.
    pub fn answers(&self, computer: &str) -> Result<(Office, Caller), String> {
        let folder = self.at(computer);
        let office = Office::open(Stage::new(computer)?, PURPOSE, move |port| {
            // A call that is cut is over: the port calls again.
            port.and_then(|mut port| answer_the_port(&folder, &mut port)).ok();
        })?;
        let port = office.friend("port")?;
        Ok((office, port))
    }

    pub fn voyage(&self, folder: &str) -> Result<Voyage, String> {
        Voyage::open(&self.at(folder), SHIP, &self.workshop.public_key())
    }
}

/// The port calls one computer once, and tells what came.
pub fn take_once(
    voyage: &Voyage,
    port: &Caller,
    address: SocketAddr,
    person: &Person,
) -> Result<(Taken, Option<String>), String> {
    let mut taken = Taken::default();
    let mut line = port.call(&address.to_string(), person).map_err(|error| error.to_string())?;
    let outcome = voyage.take_from(&mut line, &mut taken);
    let stopped = outcome.err().map(|why| why.to_string());
    if stopped.is_none() {
        line.hang_up().ok();
    }
    Ok((taken, stopped))
}

pub fn play() -> Result<Vec<String>, String> {
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| {
        said.push(format!("{what}\n    {}", outcome.replace('\n', "\n    ")));
    };
    let voyager = Voyager::sail(WATCHES)?;
    let public = voyager.workshop.public_key();
    show(
        "two days at sea, six watches a day, each signed at its end:",
        format!("{} aboard", count_watches(WATCHES)),
    );
    for computer in ["bridge", "cargo"] {
        fs::remove_dir_all(voyager.at(computer)).map_err(|error| error.to_string())?;
        fs::create_dir(voyager.at(computer)).map_err(|error| error.to_string())?;
    }
    let mended = voyager.ship.mend(&public);
    show("two of the five computers burn, and are replaced:", mended_in_words(&mended));

    let voyage = voyager.voyage("port")?;
    let (bridge, port) = voyager.answers("bridge")?;
    let cut = line_that_is_cut_after(BYTES_BEFORE_THE_CUT, bridge.address)?;
    let (before, _) = take_once(&voyage, &port, cut, &bridge.person)?;
    let (after, _) = take_once(&voyage, &port, bridge.address, &bridge.person)?;
    let is_cut_in_the_middle = !before.watches.is_empty() && !after.watches.is_empty();
    let size = |watch| fs::metadata(voyager.copy_of("bridge", watch)).map_or(0, |file| file.len());
    let is_once = before.bytes + after.bytes == (1..=WATCHES).map(size).sum();
    let outcome = match (is_cut_in_the_middle, is_once) {
        (true, true) => "every watch came, and no byte twice",
        (true, false) => "SOME BYTES CAME TWICE",
        (false, _) => "NOTHING WAS CUT",
    };
    show("at the quay the line is cut, and the port calls again:", outcome.to_owned());
    let kept = voyager.seals.last();
    let checked =
        |voyage: &Voyage| voyage.check(kept).map(|(good, faults)| checked_in_words(good, &faults));
    show("with the last seal, that the ship told by radio:", checked(&voyage)?);

    // The night when the cold stopped.
    let change = |watch: u64, bytes: Vec<u8>| {
        fs::write(voyager.copy_of("bridge", watch), bytes).map_err(|error| error.to_string())
    };
    let read =
        |watch| fs::read(voyager.copy_of("bridge", watch)).map_err(|error| error.to_string());
    let mut night = read(NIGHT)?;
    night[2_000] ^= 1;
    change(NIGHT, night)?;
    change(NIGHT + 1, read(NIGHT - 1)?)?;
    let of_the_insurer = voyager.voyage("insurer")?;
    let (taken, _) = take_once(&of_the_insurer, &port, bridge.address, &bridge.person)?;
    show("somebody changes a night on the bridge, for the insurer:", taken_in_words(&taken, &[]));
    for computer in ["engine", "mess", "lifeboat"] {
        let (office, port) = voyager.answers(computer)?;
        take_once(&of_the_insurer, &port, office.address, &office.person)?;
    }
    show("the insurer asks the other computers too:", checked(&of_the_insurer)?);
    let without = voyager.voyage("without")?;
    let left = (1..WATCHES - 1).filter(|watch| *watch != NIGHT);
    voyager.workshop.copy_pages("insurer", "without", left)?;
    show("a voyage without that night, and without its end:", checked(&without)?);

    let listened = voyager.voyage("listened")?;
    let call = |address| take_once(&listened, &port, address, &bridge.person);
    let (_, loot) = bridge.attacked(Attack::Listen, call)?;
    let read = if is_read(&loot, "hold 1") { "THE WATCHES" } else { "nothing" };
    show("somebody listens at the quay:", format!("they read {read}"));
    let stranger = bridge.stranger("stranger")?;
    let refused = take_once(&listened, &stranger, bridge.address, &bridge.person).err();
    show("a stranger calls the bridge:", refused.unwrap_or_else(|| "THEY ARE LET IN".to_owned()));
    Ok(said)
}
