//! cold-chain: the temperatures of a truck, signed hour by hour, and a verdict that the driver, the carrier and the client all read alike.
//!
//! cold-chain                        plays a journey with a door left open, and those who would rather not have it known
//! cold-chain new-keys <truck>       `truck-12.secret`, for the box in the truck, and `truck-12.public`, for the clients
//! cold-chain record  <folder> <truck.secret> <measures.csv>      lines such as `2027-06-12 14:05,probe-3,-18.42`
//! cold-chain deliver <folder> <truck.public>                     the seal that the client keeps with the goods
//! cold-chain judge   <folder> <truck.public> <limit> <minutes> <seal, or the file where it is>

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

#[path = "../shared/clock.rs"]
mod clock;
mod cold;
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
#[path = "../shared/seal.rs"]
mod seal;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/workshop.rs"]
mod workshop;

use clock::written;
use cold::{Celsius, Logger, Rule, Verdict, judge, read_measures};
use counted::counted;
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use seal::seal_from;
use signed_pages::{last_number, read_page};

const USAGE: &str = "usage: cold-chain
       cold-chain new-keys <truck>
       cold-chain record  <folder> <truck.secret> <measures.csv>
       cold-chain deliver <folder> <truck.public>
       cold-chain judge   <folder> <truck.public> <limit> <minutes> <seal, or the file where it is>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-keys", truck] => {
            keygen(Path::new(&format!("{truck}.secret")), Path::new(&format!("{truck}.public")))
        }
        ["record", folder, secret, measures] => {
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let text = fs::read_to_string(measures);
            let measures = read_measures(&text.map_err(|error| format!("{measures}: {error}"))?)
                .map_err(|why| format!("{measures}, {why}"))?;
            let public = key.public_key().to_bytes();
            let mut logger = Logger::open(Path::new(folder), &name_of_key(secret)?, &public)?;
            let given = measures.len();
            let measures = logger.not_signed_yet(measures);
            let pages = logger.record(&measures, &key)? as u64;
            let signed = match given - measures.len() {
                0 => String::new(),
                known => format!("{} signed before, ", counted(known as u64, "measure")),
            };
            let measures = counted(measures.len() as u64, "measure");
            Ok(format!("{signed}{measures} in {}", counted(pages, "signed page")))
        }
        ["deliver", folder, public] => {
            let key = read_public_key(Path::new(public))?;
            let folder = Path::new(folder);
            let page = read_page(folder, last_number(folder)?, &name_of_key(public)?, &key);
            Ok(hex::encode(&page.map_err(|why| format!("the last page: {why}"))?.seal))
        }
        ["judge", folder, public, limit, minutes, seal] => {
            let minutes = minutes.parse().map_err(|_| format!("{minutes}: a number of minutes"))?;
            let rule = Rule { limit: Celsius::read(limit)?, minutes };
            let (truck, key) = (name_of_key(public)?, read_public_key(Path::new(public))?);
            let verdict = judge(Path::new(folder), &truck, &key, rule, &seal_from(seal)?)?;
            let is_good = [&verdict.too_warm, &verdict.silent].iter().all(|found| found.is_empty());
            let told = told(&verdict, rule);
            if is_good && verdict.faults.is_empty() { Ok(told) } else { Err(told.into()) }
        }
        _ => Err(USAGE.into()),
    }
}

/// `keys/truck-12.public` is the key of `truck-12`.
fn name_of_key(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    name.map(str::to_owned).ok_or_else(|| format!("{path}: this is no name of a key"))
}

/// What both parties read.
fn told(verdict: &Verdict, rule: Rule) -> String {
    let when = |seconds: Option<u64>| seconds.map_or("nothing".to_owned(), written);
    let mut lines = vec![format!(
        "{}, from {} to {}",
        counted(verdict.measures, "measure"),
        when(verdict.first_seconds),
        when(verdict.last_seconds)
    )];
    for warm in &verdict.too_warm {
        let highest = warm.highest.map_or(String::new(), |highest| format!(", up to {highest}"));
        lines.push(format!(
            "{}: above {} for {}, from {}{highest}",
            warm.probe,
            rule.limit,
            counted(warm.minutes(), "minute"),
            written(warm.from_seconds)
        ));
    }
    for silent in &verdict.silent {
        lines.push(format!(
            "{}: no measure for {}, from {}",
            silent.probe,
            counted(silent.minutes(), "minute"),
            written(silent.from_seconds)
        ));
    }
    lines.extend(verdict.faults.iter().cloned());
    if lines.len() == 1 {
        let minutes = counted(rule.minutes, "minute");
        lines
            .push(format!("never above {} for more than {minutes}: the cold was kept", rule.limit));
    }
    lines.join("\n")
}
