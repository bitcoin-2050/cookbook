//! watch-a-fleet: two hundred machines at customers', and one of them was changed this night.
//!
//! watch-a-fleet                               plays six machines, a night, and somebody who changes one of them
//! watch-a-fleet new-keys <name>               the keys of a call: once for the watch, once for each machine
//! watch-a-fleet new-signer <name>             a key that signs: one for the releases, one for the journal
//! watch-a-fleet sign   <folder> <maker.secret> <list>        at the maker's, once for each release
//! watch-a-fleet report <folder> <list> <maker.public> <address> <machine.secret> <watch.public>       on each machine, each night
//! watch-a-fleet begin  <watch> <journal.public>              once: no other key closes the journal of this watch
//! watch-a-fleet serve  <address> <watch.secret> <machines> <watch>
//! watch-a-fleet look   <machines> <watch> <last release>
//! watch-a-fleet close  <watch> <journal.secret>              each evening: a signed page of the journal
//! watch-a-fleet journal <watch> <journal.public> [seal]      later: every report, from the pages that nobody has changed

use std::error::Error;
use std::ffi::OsString;
use std::io;
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_primitives::hex;
use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/day_book.rs"]
mod day_book;
mod demonstration;
#[path = "../shared/evening.rs"]
mod evening;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
#[path = "../../shrincs/signed-folder/list.rs"]
mod list;
mod machine;
#[path = "../shared/office.rs"]
mod office;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
#[path = "../shared/seal.rs"]
mod seal;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
mod watch;
#[path = "../shared/whole_lines.rs"]
mod whole_lines;

use clock::now_seconds;
use counted::counted;
use evening::last_seal_again;
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use machine::{PURPOSE, Report, check_release, inspect, tell};
use seal::seal_from;
use watch::{JOURNAL, OWNER, State, Watch};

const USAGE: &str = "usage: watch-a-fleet
       watch-a-fleet new-keys <name>
       watch-a-fleet new-signer <name>
       watch-a-fleet sign   <folder> <maker.secret> <list>
       watch-a-fleet report <folder> <list> <maker.public> <address> <machine.secret> <watch.public>
       watch-a-fleet begin  <watch> <journal.public>
       watch-a-fleet serve  <address> <watch.secret> <machines> <watch>
       watch-a-fleet look   <machines> <watch> <last release>
       watch-a-fleet close  <watch> <journal.secret>
       watch-a-fleet journal <watch> <journal.public> [seal, or the file where it is]";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            let mark = fingerprint(&person.key);
            Ok(format!("{name}.secret: keep it here\n{name}.public: for the other end, {mark}"))
        }
        ["new-signer", name] => {
            keygen(Path::new(&format!("{name}.secret")), Path::new(&format!("{name}.public")))
        }
        ["sign", folder, secret, signed] => {
            check_release(Path::new(folder))?;
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let content = list::sign(&key, Path::new(folder), Path::new(signed))?;
            Ok(format!("{signed}: {} signed", counted(content.files.len() as u64, "file")))
        }
        ["report", folder, signed, maker, address, secret, watch] => {
            let maker = read_public_key(Path::new(maker))?;
            let report = inspect(Path::new(folder), Path::new(signed), &maker);
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            tell(caller.call(address, &read_person(watch)?)?, &report)?;
            Ok(format!("told: {}", in_words(&report)))
        }
        ["begin", folder, public] => {
            Watch::open(Path::new(folder))?.begin(&read_public_key(Path::new(public))?)?;
            Ok(format!("{folder}: its journal is closed by the key of {public}, and by no other"))
        }
        ["serve", address, secret, machines, folder] => {
            let watch = Watch::open(Path::new(folder))?;
            serve_machines(watch, address, secret, machines)
        }
        ["look", machines, folder, last_release] => {
            let last_release = last_release
                .parse()
                .map_err(|_| format!("{last_release}: the number of a release"))?;
            let watch = Watch::open(Path::new(folder))?;
            let states = watch.look(Path::new(machines), last_release, now_seconds()?)?;
            let lines = states.iter().map(|(name, state)| format!("{name}: {state}"));
            let told = lines.collect::<Vec<_>>().join("\n");
            let is_good = states.values().all(|state| *state == State::Sound);
            if is_good { Ok(told) } else { Err(told.into()) }
        }
        ["close", folder, secret] => {
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let seal = Watch::open(Path::new(folder))?.close_day(&key)?;
            let (pages, public) = (Path::new(folder).join(JOURNAL), key.public_key().to_bytes());
            let again = || {
                last_seal_again(&mut io::stdout(), &pages, OWNER, &public, "no machine reported")
            };
            Ok(hex::encode(&seal.ok_or_else(again)?))
        }
        ["journal", folder, public, ref seal @ ..] if seal.len() < 2 => {
            let kept = seal.first().map(|seal| seal_from(seal)).transpose()?;
            let key = read_public_key(Path::new(public))?;
            let watch = Watch::open(Path::new(folder))?;
            let (mut told, faults) = watch.journal(&key, kept.as_ref())?;
            told += &counted(told.lines().count(), "report");
            told.extend(faults.iter().map(|why| format!("\n{why}")));
            if faults.is_empty() { Ok(told) } else { Err(told.into()) }
        }
        _ => Err(USAGE.into()),
    }
}

fn serve_machines(
    watch: Watch,
    address: &str,
    secret: &str,
    machines: &str,
) -> Result<String, Box<dyn Error>> {
    let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(machines)?)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::note(format_args!("the watch waits for its machines on {address}"));
    serve(&listener, &Arc::new(door), move |caller, machine| {
        let heard = machine.map_err(|error| error.to_string()).and_then(|mut machine| {
            let report = watch.hear(&mut machine, now_seconds()?)?;
            machine.hang_up().ok();
            Ok(in_words(&report))
        });
        command::note(format_args!("{caller}: {}", heard.unwrap_or_else(|why| why)));
    })?;
    Ok("no call comes any more".to_owned())
}

fn in_words(report: &Report) -> String {
    let version = report.version.map_or("unknown".to_owned(), |version| version.to_string());
    if report.faults.is_empty() {
        format!("release {version}, as it was signed")
    } else {
        format!("release {version}, {}", report.faults.join("; "))
    }
}
