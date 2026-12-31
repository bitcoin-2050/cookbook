//! custody-log: who had an exhibit since the day it was taken, and whether what it holds is still the same.
//!
//! custody-log                       plays four people and a telephone, then somebody who changes what happened
//! custody-log new-keys <name>       `ana.secret`, that Ana keeps on her, and `ana.public` for the folder of the people
//! custody-log taken    <log> <people> <exhibit> <content> <officer.secret> <witness.secret>
//! custody-log handed   <log> <people> <exhibit> <giver.secret> <receiver.secret>
//! custody-log opened   <log> <people> <exhibit> <content> <holder.secret> <witness.secret>
//! custody-log returned <log> <people> <exhibit> <holder.secret> <witness.secret>
//! custody-log seal     <log> <people>          the 64 characters to write in the minutes
//! custody-log check    <log> <people> <seal>   the seal, or the file where it is

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../shared/clock.rs"]
mod clock;
#[cfg(test)]
#[path = "../shared/clock_tests.rs"]
mod clock_tests;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod custody;
mod demonstration;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/signed-journal/journal.rs"]
mod journal;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
#[path = "../shared/seal.rs"]
mod seal;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;

use clock::{now_seconds, written};
use counted::counted;
use custody::{Act, Custody, Kind, Log, People, check};
use files::hash_of;
use keys::{keygen, read_secret_key, structure_of_keys};
use seal::seal_from;

const USAGE: &str = "usage: custody-log
       custody-log new-keys <name>
       custody-log taken    <log> <people> <exhibit> <content> <officer.secret> <witness.secret>
       custody-log handed   <log> <people> <exhibit> <giver.secret> <receiver.secret>
       custody-log opened   <log> <people> <exhibit> <content> <holder.secret> <witness.secret>
       custody-log returned <log> <people> <exhibit> <holder.secret> <witness.secret>
       custody-log seal     <log> <people>
       custody-log check    <log> <people> <seal, or the file where it is>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-keys", name] => {
            keygen(Path::new(&format!("{name}.secret")), Path::new(&format!("{name}.public")))
        }
        ["seal", log, people] => {
            let log = Log::open(Path::new(log), People::in_folder(Path::new(people))?)?;
            let seal = log.custody.seals.last().ok_or("no act is in this log yet")?;
            Ok(hex::encode(seal))
        }
        ["check", log, people, seal] => {
            let people = People::in_folder(Path::new(people))?;
            let (custody, place) = check(Path::new(log), &people, &seal_from(seal)?)?;
            Ok(told(&custody, place))
        }
        [verb, log, people, exhibit, ref content @ .., holder, other] => {
            let kind = Kind::of(verb).ok_or(USAGE)?;
            let content = match (kind, content) {
                (Kind::Taken | Kind::Opened, [file]) => Some(hash_of(Path::new(file))?.1),
                (Kind::Handed | Kind::Returned, []) => None,
                _ => return Err(USAGE.into()),
            };
            let structure = structure_of_keys()?;
            let [holder_key, other_key] =
                [holder, other].map(|key| read_secret_key(Path::new(key), structure));
            let mut log = Log::open(Path::new(log), People::in_folder(Path::new(people))?)?;
            let act = Act {
                kind,
                exhibit: exhibit.to_owned(),
                time_seconds: now_seconds()?, // once the log is ours: another act may have been written while this one waited
                holder: name_of_key(holder)?,
                other: name_of_key(other)?,
                content,
            };
            let line = act.to_string();
            log.add(act, &holder_key?, &other_key?)?;
            Ok(line)
        }
        _ => Err(USAGE.into()),
    }
}

/// `keys/ana.secret` is the key of `ana`.
fn name_of_key(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    name.map(str::to_owned).ok_or_else(|| format!("{path}: this is no name of a key"))
}

/// What the court reads: each act, where each exhibit is, and what the seal covers.
fn told(custody: &Custody, place: usize) -> String {
    let mut lines = Vec::new();
    for act in &custody.acts {
        let content = match custody.is_the_first_content(act) {
            Some(true) if act.kind == Kind::Opened => ": the same content as on the first day",
            Some(false) => ": THE CONTENT IS NOT THAT OF THE FIRST DAY",
            _ => "",
        };
        lines.push(format!("{}  {act}{content}", written(act.time_seconds)));
    }
    for (name, exhibit) in &custody.exhibits {
        lines.push(match &exhibit.holder {
            Some(holder) => format!("{name} is with {holder}"),
            None => format!("{name} was returned"),
        });
    }
    let acts = counted(custody.acts.len() as u64, "act");
    lines.push(match custody.acts.len() - place {
        0 => format!("{acts}, each signed by two people, up to that of your seal"),
        since => format!("{acts}, each signed by two people, {since} of them since your seal"),
    });
    lines.join("\n")
}
