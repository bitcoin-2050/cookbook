//! send-run: the reads of a sequencer for one hospital, packed in blocks, signed as a whole, and given over a line that falls.
//!
//! send-run                       plays a centre, two hospitals, a line that is cut, and those who would mix up two patients
//! send-run new-centre <name>     the key that signs the deliveries
//! send-run new-keys <name>       the keys of a call: once for the centre, once for each hospital
//! send-run pack  <centre.secret> <deliveries> <hospital> <run> <sample.fastq>…     gives the line of the delivery
//! send-run serve <address> <call.secret> <folder of the hospitals> <deliveries>
//! send-run take  <address> <hospital.secret> <call.public> <centre.public> <folder> <run> [line, or the file where it is]
//! send-run check <folder> <run> <centre.public> [line, or the file where it is]
//! send-run reads <folder> <run> <centre.public> <sample> <sample.fastq>

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bitcoin2050_primitives::hex;
use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../shared/bad_line.rs"]
mod bad_line;
mod block;
mod call;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod delivery;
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
#[path = "../shared/seal.rs"]
mod seal;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/turn.rs"]
mod turn;

use call::{NotTaken, PURPOSE, Shelf, Taken, answer_a_hospital};
use counted::counted;
use delivery::{Delivery, Digest, List};
use files::{Readers, write_new};
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use seal::seal_from;

/// How many times a hospital calls again when its line is cut.
const MOST_CALLS: u32 = 20;
const TIME_BETWEEN_CALLS: Duration = Duration::from_secs(1);
const USAGE: &str = "usage: send-run
       send-run new-centre <name>
       send-run new-keys <name>
       send-run pack  <centre.secret> <deliveries> <hospital> <run> <sample.fastq>…
       send-run serve <address> <call.secret> <folder of the hospitals> <deliveries>
       send-run take  <address> <hospital.secret> <call.public> <centre.public> <folder> <run> [line, or the file where it is]
       send-run check <folder> <run> <centre.public> [line, or the file where it is]
       send-run reads <folder> <run> <centre.public> <sample> <sample.fastq>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-centre", name] => {
            keygen(Path::new(&format!("{name}.secret")), Path::new(&format!("{name}.public")))
        }
        ["new-keys", name] => {
            let mark = fingerprint(&new_key_files(name)?.key);
            Ok(format!("{name}.secret: keep it here\n{name}.public: for the other end, {mark}"))
        }
        ["pack", secret, deliveries, hospital, run, ref samples @ ..] if !samples.is_empty() => {
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let folder = Path::new(deliveries).join(hospital);
            fs::create_dir_all(&folder).map_err(|error| format!("{deliveries}: {error}"))?;
            let samples: Vec<PathBuf> = samples.iter().map(PathBuf::from).collect();
            let list = Delivery::at(&folder, run)?.pack(run, hospital, &samples, &key)?;
            Ok(hex::encode(&list.line))
        }
        ["serve", address, secret, hospitals, deliveries] => {
            serve_hospitals(address, secret, hospitals, deliveries)
        }
        ["take", address, secret, call, centre, folder, run, ref line @ ..] if line.len() < 2 => {
            let expected = line_from(line)?;
            let hospital = Path::new(secret).file_stem().and_then(|name| name.to_str());
            let hospital = hospital.ok_or("this is no name of a key")?;
            let public_key = read_public_key(Path::new(centre))?;
            let shelf = Shelf::open(Path::new(folder), (run, hospital), &public_key)?;
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let taken = take(&shelf, &caller, (address, call), expected.as_ref())?;
            told(taken.refused.is_empty(), taken_in_words(&taken))
        }
        ["check", folder, run, centre, ref line @ ..] if line.len() < 2 => {
            let delivery = Delivery::at(Path::new(folder), run)?;
            let key = read_public_key(Path::new(centre))?;
            let list = delivery.read_list(&key, line_from(line)?.as_ref())?;
            let damaged = delivery.damaged(&list)?;
            told(damaged.is_empty(), checked_in_words(&list, &damaged))
        }
        ["reads", folder, run, centre, sample, fastq] => {
            let delivery = Delivery::at(Path::new(folder), run)?;
            let list = delivery.read_list(&read_public_key(Path::new(centre))?, None)?;
            let mut count = 0;
            write_new(Path::new(fastq), Readers::OwnerOnly, |file| {
                let reads = delivery.reads(&list, sample, file);
                count = reads.map_err(std::io::Error::other)?;
                Ok(())
            })?;
            Ok(format!("{sample}: {}", counted(count, "read")))
        }
        _ => Err(USAGE.into()),
    }
}

fn told(is_right: bool, text: String) -> Result<String, Box<dyn Error>> {
    if is_right { Ok(text) } else { Err(text.into()) }
}

fn line_from(line: &[&str]) -> Result<Option<Digest>, String> {
    line.first().map(|line| seal_from(line)).transpose()
}

fn serve_hospitals(
    address: &str,
    secret: &str,
    hospitals: &str,
    deliveries: &str,
) -> Result<String, Box<dyn Error>> {
    let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(hospitals)?)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::note(format_args!("the centre waits for its hospitals on {address}"));
    let deliveries = PathBuf::from(deliveries);
    serve(&listener, &Arc::new(door), move |caller, hospital| {
        let answered = hospital.and_then(|mut hospital| {
            let given = answer_a_hospital(&deliveries, &mut hospital)?;
            Ok(format!("{}: {} given", hospital.person().name, counted(given, "byte")))
        });
        command::note(format_args!(
            "{}",
            answered.unwrap_or_else(|why| format!("{caller}: {why}"))
        ));
    })?;
    Ok("no call comes any more".to_owned())
}

/// Calls until the delivery is here. What came in a call that was cut is not asked again.
fn take(
    shelf: &Shelf,
    caller: &Caller,
    (address, call): (&str, &str),
    expected: Option<&Digest>,
) -> Result<Taken, Box<dyn Error>> {
    let centre = read_person(call)?;
    let mut last = String::new();
    for number in 1..=MOST_CALLS {
        let outcome = caller.call(address, &centre).map_err(NotTaken::from).and_then(|mut line| {
            let taken = shelf.take_from(&mut line, expected)?;
            line.hang_up().ok(); // everything came: a goodbye that is lost changes nothing
            Ok(taken)
        });
        match outcome {
            Ok(taken) => return Ok(taken),
            Err(NotTaken::Line(why)) => {
                last = why.to_string();
                command::tell(format_args!(
                    "call {number} of {MOST_CALLS}: {last}. What has come is kept"
                ));
            }
            Err(why) => return Err(why.to_string().into()),
        }
        std::thread::sleep(TIME_BETWEEN_CALLS);
    }
    Err(format!("the line falls each time, call again later: {last}").into())
}

/// `block 4`, `blocks 4, 7`.
fn blocks_in_words(numbers: &[usize]) -> String {
    let words: Vec<String> = numbers.iter().map(usize::to_string).collect();
    format!("block{} {}", if numbers.len() == 1 { "" } else { "s" }, words.join(", "))
}

fn taken_in_words(taken: &Taken) -> String {
    let count = |count: usize| counted(count as u64, "block");
    let mut lines = vec![format!("{} taken, {} here already", count(taken.blocks), taken.here)];
    if !taken.refused.is_empty() {
        let refused = blocks_in_words(&taken.refused);
        lines.push(format!("refused: {refused}: not what the centre signed"));
    }
    lines.join("\n")
}

fn checked_in_words(list: &List, damaged: &[usize]) -> String {
    let blocks = counted(list.blocks.len() as u64, "block");
    let head = format!("{} for {}: {blocks}", list.run, list.hospital);
    if damaged.is_empty() {
        return format!("{head}, as the centre signed them");
    }
    let lines = damaged.iter().filter_map(|number| {
        let sample = &list.blocks.get(number - 1)?.sample;
        Some(format!("\nblock {number}, of {sample}: missing or damaged"))
    });
    format!("{head}{}", lines.collect::<String>())
}
