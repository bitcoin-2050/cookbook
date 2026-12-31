//! ship-to-port: days without a network, each watch signed and on three computers, then two hours at the quay to give all of it.
//!
//! ship-to-port                       plays a ship, a fire, a port, and those who would rather that a night had not been
//! ship-to-port new-ship <ship>       the key that signs the watches
//! ship-to-port new-keys <name>       the keys of a call: once for each computer that answers, once for the port
//! ship-to-port watch <ship.secret> <lines.txt> <bridge> <computer> <computer>…     at the end of each watch
//! ship-to-port mend  <ship.public> <bridge> <computer> <computer>…                 after a fire, or once a day
//! ship-to-port serve <address> <computer.secret> <folder of those who may ask> <its watches>
//! ship-to-port take  <voyage> <ship.public> <port.secret> <address> <computer.public> [<address> <computer.public>]…
//! ship-to-port check <voyage> <ship.public> [seal, or the file where it is]
//! ship-to-port read  <voyage> <ship.public> <watch>

use std::error::Error;
use std::ffi::OsString;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bitcoin2050_primitives::hex;
use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../shared/bad_line.rs"]
mod bad_line;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
#[path = "../shared/office.rs"]
mod office;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
mod quay;
#[path = "../shared/seal.rs"]
mod seal;
mod ship;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/turn.rs"]
mod turn;
#[path = "../shared/workshop.rs"]
mod workshop;

use counted::{counted, one_or_many};
use files::read_small;
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use quay::{NotTaken, PURPOSE, Taken, Voyage, answer_the_port};
use seal::seal_from;
use ship::{COPIES, MOST_PAGE_BYTES, Mended, Ship};

/// How many times the port calls each computer before it gives up.
const MOST_ROUNDS: u32 = 5;
const TIME_BETWEEN_ROUNDS: Duration = Duration::from_secs(1);
const USAGE: &str = "usage: ship-to-port
       ship-to-port new-ship <ship>
       ship-to-port new-keys <name>
       ship-to-port watch <ship.secret> <lines.txt> <bridge> <computer> <computer>…
       ship-to-port mend  <ship.public> <bridge> <computer> <computer>…
       ship-to-port serve <address> <computer.secret> <folder of those who may ask> <its watches>
       ship-to-port take  <voyage> <ship.public> <port.secret> <address> <computer.public> [<address> <computer.public>]…
       ship-to-port check <voyage> <ship.public> [seal, or the file where it is]
       ship-to-port read  <voyage> <ship.public> <watch>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-ship", ship] => {
            keygen(Path::new(&format!("{ship}.secret")), Path::new(&format!("{ship}.public")))
        }
        ["new-keys", name] => {
            let mark = fingerprint(&new_key_files(name)?.key);
            Ok(format!("{name}.secret: keep it here\n{name}.public: for the other end, {mark}"))
        }
        ["watch", secret, lines, ref computers @ ..] if computers.len() >= COPIES => {
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let lines = read_small(Path::new(lines), MOST_PAGE_BYTES)?;
            let ship = Ship::new(&name_of_key(secret)?, folders(computers))?;
            let (watch, seal, copies) = ship.end_watch(&lines, &key)?;
            // Beside the answer: the seal alone goes in a file, or to the radio.
            command::tell(format_args!(
                "watch {watch} is on {}",
                counted(copies as u64, "computer")
            ));
            Ok(hex::encode(&seal))
        }
        ["mend", public, ref computers @ ..] if computers.len() >= COPIES => {
            let ship = Ship::new(&name_of_key(public)?, folders(computers))?;
            let mended = ship.mend(&read_public_key(Path::new(public))?);
            told(mended.lost.is_empty() && mended.silent.is_empty(), mended_in_words(&mended))
        }
        ["serve", address, secret, people, folder] => {
            serve_the_port(address, secret, people, folder)
        }
        ["take", folder, public, secret, ref computers @ ..]
            if !computers.is_empty() && computers.len().is_multiple_of(2) =>
        {
            let voyage = open_with(Voyage::open, folder, public)?;
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let computers: Result<Vec<_>, _> =
                computers.chunks(2).map(|one| Ok((one[0], read_person(one[1])?))).collect();
            let computers = computers.map_err(|error: Box<dyn Error>| error)?;
            let (taken, unanswered) = take(&voyage, &caller, &computers)?;
            let is_right = unanswered.is_empty() && taken.refused.is_empty();
            told(is_right, taken_in_words(&taken, &unanswered))
        }
        ["check", folder, public, ref seal @ ..] if seal.len() < 2 => {
            let kept = seal.first().map(|seal| seal_from(seal)).transpose()?;
            let (good, faults) =
                open_with(Voyage::open_existing, folder, public)?.check(kept.as_ref())?;
            told(faults.is_empty(), checked_in_words(good, &faults))
        }
        ["read", folder, public, watch] => {
            let watch = watch.parse().map_err(|_| format!("{watch}: the number of a watch"))?;
            let voyage = open_with(Voyage::open_existing, folder, public)?;
            Ok(voyage.lines(watch)?.trim_end().to_owned())
        }
        _ => Err(USAGE.into()),
    }
}

fn told(is_right: bool, text: String) -> Result<String, Box<dyn Error>> {
    if is_right { Ok(text) } else { Err(text.into()) }
}

fn folders(computers: &[&str]) -> Vec<PathBuf> {
    computers.iter().map(PathBuf::from).collect()
}

/// `open` is that of `Voyage`, which makes the folder, or the one that wants it to be there.
fn open_with(
    open: fn(&Path, &str, &[u8]) -> Result<Voyage, String>,
    folder: &str,
    public: &str,
) -> Result<Voyage, String> {
    open(Path::new(folder), &name_of_key(public)?, &read_public_key(Path::new(public))?)
}

/// `keys/swallow.public` is the key of `swallow`.
fn name_of_key(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    name.map(str::to_owned).ok_or_else(|| format!("{path}: this is no name of a key"))
}

fn serve_the_port(
    address: &str,
    secret: &str,
    people: &str,
    folder: &str,
) -> Result<String, Box<dyn Error>> {
    let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(people)?)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::note(format_args!("the watches of {folder} wait for the port on {address}"));
    let folder = PathBuf::from(folder);
    serve(&listener, &Arc::new(door), move |caller, port| {
        match port.and_then(|mut port| answer_the_port(&folder, &mut port)) {
            Ok(given) => command::note(format_args!("{caller}: {} given", counted(given, "byte"))),
            Err(error) => command::note(format_args!("{caller}: {error}")),
        }
    })?;
    Ok("no call comes any more".to_owned())
}

/// Asks each computer for what is missing, and again those whose line was cut. What came is kept from one call to the next. Gives the
/// computers that never answered to the end, with the reason.
fn take(
    voyage: &Voyage,
    caller: &Caller,
    computers: &[(&str, Person)],
) -> Result<(Taken, Vec<String>), String> {
    let mut taken = Taken::default();
    let mut left: Vec<_> = computers.iter().collect();
    let mut unanswered = Vec::new();
    for round in 0..MOST_ROUNDS {
        if round > 0 {
            std::thread::sleep(TIME_BETWEEN_ROUNDS);
        }
        unanswered.clear();
        let mut again = Vec::new();
        for computer in left {
            let (address, person) = computer;
            let outcome = take_from_one(voyage, caller, address, person, &mut taken);
            match outcome {
                Ok(()) => {}
                Err(NotTaken::Here(why)) => return Err(why),
                Err(why) => {
                    // A minute of silence at the quay would look like a program that is lost.
                    command::tell(format_args!(
                        "{address}, call {} of {MOST_ROUNDS}: {why}",
                        round + 1
                    ));
                    unanswered.push(format!("{address}: {why}"));
                    again.push(computer);
                }
            }
        }
        if again.is_empty() {
            break;
        }
        left = again;
    }
    Ok((taken, unanswered))
}

fn take_from_one(
    voyage: &Voyage,
    caller: &Caller,
    address: &str,
    person: &Person,
    taken: &mut Taken,
) -> Result<(), NotTaken> {
    let mut line = caller.call(address, person)?;
    voyage.take_from(&mut line, taken)?;
    line.hang_up().ok(); // everything came: a goodbye that is lost changes nothing
    Ok(())
}

fn taken_in_words(taken: &Taken, unanswered: &[String]) -> String {
    let watches = count_watches(taken.watches.len() as u64);
    let mut lines = vec![format!("{watches} taken, {}", counted(taken.bytes, "byte"))];
    lines.extend(taken.refused.iter().map(|why| format!("refused: {why}")));
    if !unanswered.is_empty() {
        let computers = counted(unanswered.len() as u64, "computer");
        lines.push(format!("{computers} did not answer to the end:"));
        lines.extend(unanswered.iter().map(|why| format!("  {why}")));
    }
    lines.join("\n")
}

fn count_watches(count: u64) -> String {
    one_or_many(count, "watch", "watches")
}

fn mended_in_words(mended: &Mended) -> String {
    let copies = one_or_many(mended.copies_made_again, "copy", "copies");
    let mut lines = vec![format!("{}, {copies} made again", count_watches(mended.watches))];
    lines.extend(mended.lost.iter().map(|watch| format!("watch {watch}: no good copy is left")));
    lines.extend(mended.silent.iter().map(|computer| format!("{computer}: it takes no copy")));
    lines.join("\n")
}

fn checked_in_words(good: u64, faults: &[String]) -> String {
    let good = format!("{} as the ship signed them", count_watches(good));
    [vec![good], faults.to_vec()].concat().join("\n")
}
