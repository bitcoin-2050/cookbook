//! Reads an electricity meter once a month, over a line that is paid by the byte, cut now and then, and open to who listens.
//!
//! `smart-meter`: the month of one house, and a neighbour with a modem
//! `smart-meter board <port>`: the same, with the meter on a board at the end of a cable

extern crate alloc;

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::process::ExitCode;

#[path = "../shared/board.rs"]
mod board;
#[path = "../shared/cable.rs"]
mod cable;
#[path = "../shared/command.rs"]
mod command;
mod device;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/numbers.rs"]
mod numbers;
mod on_a_board;
#[path = "../shared/sealed.rs"]
mod sealed;
mod server;
#[path = "../shared/simulated.rs"]
mod simulated;

use command::{Told, run};
use device::{MESSAGES_PER_KEY, Meter};
use sealed::{Archive, Direction, PairingKey, Sealer};
use server::{Month, Receiving, Report};
use simulated::{Flash, Simulated, pairing_key};

const DAYS: usize = 30;
const QUARTERS_PER_DAY: usize = 96;
const DECEMBER: u16 = 12;
const FIRST_INDEX: i64 = 18_402_377;
/// The hours when electricity costs less.
const NIGHT: std::ops::Range<usize> = 0..6;

fn main() -> ExitCode {
    run(|words| match words {
        [] => one_month(),
        ["board", port] => on_a_board::one_month(port),
        _ => Err("usage: smart-meter [board <port>]".into()),
    })
}

/// The meter and the server of the company, that received the same key by cable.
fn paired(key: &PairingKey) -> Result<(Meter<Flash>, Receiving<Flash>), Box<dyn Error>> {
    let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
    let sealer = Sealer::new(start.clone(), Flash::new(start.clone()));
    let kept = Flash::new(start.clone());
    Ok((Meter::new(sealer), Receiving::new(start, kept, Report::default())))
}

/// The server starts again, from what is in its files.
fn restarted(server: &Receiving<Flash>) -> Receiving<Flash> {
    Receiving::new(server.kept.saved(), server.kept.clone(), server.report().clone())
}

/// What the company keeps of one meter: in the memory here, and in your tables with you.
#[derive(Default)]
struct Database {
    /// By the number of their month, each as far as it came. One that does not open stays here, for who looks into it.
    reports: BTreeMap<u16, Vec<u8>>,
    months: BTreeMap<u16, Month>,
}

impl Database {
    fn write(&mut self, report: &Report) {
        self.reports.insert(report.month, report.to_bytes());
        if let Ok(month) = report.open() {
            self.months.insert(month.number, month);
        }
    }

    /// For `Receiving::beside`, when your server starts.
    fn last_report(&self) -> Report {
        let last = self.reports.values().next_back();
        last.and_then(|bytes| Report::from_bytes(bytes)).unwrap_or_default()
    }
}

fn consumed_in(quarters: &[i32]) -> i64 {
    quarters.iter().copied().map(i64::from).sum()
}

fn one_month() -> Told {
    let quarters = month_of_a_house(1);
    let last_index = FIRST_INDEX + consumed_in(&quarters);
    let (mut meter, mut server) = paired(&pairing_key()?)?;
    meter.close_month(DECEMBER, FIRST_INDEX, last_index, &quarters)?;

    let mut database = Database::default();
    let mut line = Simulated::new(6);
    let (mut sent, mut cuts) = (Vec::new(), 0);
    let has_everything = meter.send(|message| {
        sent.push(message.to_vec());
        if line.below(100) < 30 {
            cuts += 1; // the piece or its answer is lost: the meter says the same again
            return None;
        }
        let write = |report: &Report| {
            database.write(report);
            Ok(()) // or why your database refused
        };
        server.receive_in_database(message, write).ok()
    })?;
    if !has_everything {
        return Err("the line is dead: the meter calls again in an hour".into());
    }

    // The server takes an update: it starts again from its two files.
    let mut server =
        Receiving::new(server.kept.saved(), server.kept.clone(), database.last_report());

    let every_piece: BTreeSet<&Vec<u8>> = sent.iter().collect();
    let sealed_bytes: usize = every_piece.iter().map(|piece| piece.len()).sum();
    let month = database.months.get(&DECEMBER).ok_or("the month is not in the database")?;
    let at_night: i32 = month
        .quarters
        .chunks(QUARTERS_PER_DAY)
        .flat_map(|day| &day[4 * NIGHT.start..4 * NIGHT.end])
        .sum();
    let kilowatt_hours =
        |watt_hours: i64| format!("{}.{:03} kWh", watt_hours / 1000, watt_hours % 1000);
    let mut told = vec![
        format!(
            "{} quarters of an hour, 2 bytes each: {} bytes",
            quarters.len(),
            quarters.len() * 2
        ),
        format!("sent: {sealed_bytes} bytes in {} pieces, sealed", every_piece.len()),
        format!("and {cuts} of them again, that the line had lost"),
        format!(
            "month {}: {}, and the quarters add up to it",
            month.number,
            kilowatt_hours(month.consumed)
        ),
        format!("at night: {}", kilowatt_hours(at_night.into())),
        String::new(),
    ];
    told.extend(a_neighbour_tries(&sent, &mut meter, &mut server)?);
    Ok(told)
}

/// Somebody on the same line, who would like to know when the house is empty, and to pay less.
fn a_neighbour_tries(
    sent: &[Vec<u8>],
    meter: &mut Meter<Flash>,
    server: &mut Receiving<Flash>,
) -> Told {
    let verdict = |received: Result<Vec<u8>, Box<dyn Error>>| match received {
        Ok(_) => "taken".to_owned(),
        Err(refusal) => format!("refused, {refusal}"),
    };
    let first = sent.first().ok_or("nothing was sent")?;
    let (mut false_meter, mut false_server) = paired(&pairing_key()?)?;
    let mut told =
        vec![format!("a neighbour listens to the line: {}", verdict(false_server.receive(first)))];
    told.push(format!("they send December again in January: {}", verdict(server.receive(first))));

    told.push(format!(
        "again, after the server has started again: {}",
        verdict(restarted(server).receive(first))
    ));

    false_meter.close_month(DECEMBER + 1, FIRST_INDEX, FIRST_INDEX + 1, &[1])?;
    let mut false_piece = false_meter.next_message()?.ok_or("no false piece")?;
    false_piece[..4].copy_from_slice(&(sent.len() as u32 + 5).to_be_bytes());
    told.push(format!("they send a month of 1 Wh: {}", verdict(server.receive(&false_piece))));

    // They say "I have everything" in the place of the server, so that the company never gets the month.
    let quarters = month_of_a_house(2);
    meter.close_month(DECEMBER + 1, 0, consumed_in(&quarters), &quarters)?;
    let waits = meter.next_message()?.ok_or("nothing to send")?;
    let false_answer =
        false_server.receive(&false_meter.next_message()?.ok_or("no false piece")?)?;
    let heard = match meter.hear(&false_answer) {
        Ok(()) => "the meter believes it".to_owned(),
        Err(refusal) => format!("refused, {refusal}"),
    };
    told.push(format!("they answer in the place of the server: {heard}"));
    if meter.next_message()? != Some(waits) {
        return Err("the meter forgot what it had to send".into());
    }
    let mut thief = Archive::new(meter.memory().clone());
    let opened = sent.iter().filter(|message| thief.open(message).is_ok()).count();
    told.push(format!(
        "they open the meter, and read its keys: they open {opened} of the {} pieces",
        sent.len()
    ));
    Ok(told)
}

/// The fridge all the time, the lights and the kitchen at the hours when people are there, and a machine to wash now and then.
fn month_of_a_house(seed: u64) -> Vec<i32> {
    let mut noise = Simulated::new(seed);
    (0..DAYS * QUARTERS_PER_DAY)
        .map(|quarter| {
            let people = match quarter % QUARTERS_PER_DAY / 4 {
                0..6 => 0,
                6..9 => 140,
                9..18 => 35,
                18..23 => 190,
                _ => 10,
            };
            let machine = if noise.below(60) == 0 { 450 } else { 0 };
            (28 + people + machine + noise.noise(9)).max(0)
        })
        .collect()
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
