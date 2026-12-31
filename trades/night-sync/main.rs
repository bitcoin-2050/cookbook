//! night-sync: the validators of the buses give their day to the depot, and take the blocked cards of tomorrow.
//!
//! night-sync                      plays a depot, a bus, and somebody on the Wi-Fi of the yard
//! night-sync new-keys <name>
//! night-sync depot <address> <secret key> <folder of the keys of the buses> <folder of the journals> <folder of the catalogue>
//! night-sync bus <address> <secret key> <public key of the depot> <validations.csv> <room in bytes> <folder of the packs>

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod night;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
#[path = "../../mempool-cluster/shared/order.rs"]
mod order;
#[path = "../../mempool-cluster/offline-pack/pack.rs"]
mod pack;
#[cfg(test)]
mod tests;
use counted::counted;

use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bitcoin2050_private_line::{
    CallError, Caller, Door, KnownPeer, OwnKey, PeopleInFolder, fingerprint, new_key_files,
    read_person, serve,
};

use night::{Depot, OnBoard, PURPOSE, come_home};

const USAGE: &str = "usage: night-sync
       night-sync new-keys <name>
       night-sync depot <address> <secret key> <keys of the buses> <journals> <catalogue>
       night-sync bus <address> <secret key> <public key of the depot> <validations.csv> <room in bytes> <packs>";
/// A driver who waits at the gate of the yard does not wait for a minute.
const TIME_TO_BEGIN: Duration = Duration::from_secs(20);

/// What the depot writes for each call: who came, and what was done, or why not.
fn answer_a_bus(depot: &Depot, address: SocketAddr, bus: Result<KnownPeer, CallError>) -> String {
    let mut bus = match bus {
        Ok(bus) => bus,
        Err(refusal) => return format!("{address}: {refusal}"),
    };
    let name = bus.person().name.clone();
    let night = match depot.night_of(&mut bus) {
        Ok(night) => night,
        Err(reason) => return format!("{name}: {reason}"),
    };
    let another = night.counted_twice.map_or(String::new(), |number| {
        format!(
            "; NOTHING of its day: validation {number} is another one here, its count began again"
        )
    });
    let done = format!(
        "{name}: {} kept, up to {}{another}; {} sent, {} bytes",
        counted(night.kept, "validation"),
        night.last_number,
        counted(night.packs, "pack"),
        night.bytes
    );
    // Only the goodbye of the bus says that it has every pack.
    match bus.hang_up() {
        Ok(()) => done,
        Err(error) => format!("{done}; but it left before the end: {error}"),
    }
}

fn depot(
    address: &str,
    secret: &str,
    buses: &str,
    journals: &str,
    catalogue: &str,
) -> Result<(), String> {
    let depot = Arc::new(Depot::open(Path::new(journals), Path::new(catalogue))?);
    let people = PeopleInFolder::new(buses).map_err(|error| error.to_string())?;
    let own_key = OwnKey::from_file(secret).map_err(|error| error.to_string())?;
    let door = Door::new(PURPOSE, own_key, people).map_err(|error| error.to_string())?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::note(format_args!("the depot waits on {address}"));
    serve(&listener, &Arc::new(door), move |address, bus| {
        command::note(answer_a_bus(&depot, address, bus));
    })
    .map_err(|error| format!("{address}: {error}"))
}

fn bus(words: &[&str; 6]) -> Result<String, String> {
    let [address, secret, depot, validations, room, on_board] = *words;
    let room_bytes: i64 =
        room.parse().map_err(|_| format!("{room}: the room is a number of bytes"))?;
    let day = fs::read_to_string(validations).map_err(|error| format!("{validations}: {error}"))?;
    let own_key = OwnKey::from_file(secret).map_err(|error| error.to_string())?;
    let depot = read_person(depot).map_err(|error| error.to_string())?;
    let on_board = OnBoard::open(Path::new(on_board))?;
    let caller = Caller::new(PURPOSE, own_key).within(TIME_TO_BEGIN);
    let line = caller.call(address, &depot).map_err(|error| error.to_string())?;
    let home = come_home(line, &day, room_bytes, &on_board)?;
    let told = format!(
        "the depot has the validations up to {}; {} on board, {} bytes of {room_bytes}",
        home.depot_has_up_to,
        counted(home.packs.len(), "pack"),
        home.bytes
    );
    match home.unread {
        None => Ok(told),
        Some(line) => Err(format!("{told}\n{validations}: {line}")),
    }
}

fn new_keys(name: &str) -> Result<String, String> {
    let person = new_key_files(name).map_err(|error| error.to_string())?;
    Ok(format!(
        "{name}.secret: keep it here\n{name}.public: for the other end, {}",
        fingerprint(&person.key)
    ))
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let printed = run(&words).and_then(|said| {
        if said.is_empty() { Ok(()) } else { command::say(said).map_err(|error| error.to_string()) }
    });
    match printed {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            command::tell(format_args!("night-sync: {error}"));
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[&str]) -> Result<String, String> {
    match words {
        [] => demonstration::run().map(|lines| lines.join("\n")).map_err(|error| error.to_string()),
        ["new-keys", name] => new_keys(name),
        ["depot", address, secret, buses, journals, catalogue] => {
            depot(address, secret, buses, journals, catalogue).map(|()| String::new())
        }
        ["bus", address, secret, depot, validations, room, on_board] => {
            bus(&[address, secret, depot, validations, room, on_board])
        }
        ["--help" | "-h"] => Ok(USAGE.to_owned()),
        _ => Err(USAGE.to_owned()),
    }
}
