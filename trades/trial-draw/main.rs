//! Draws which treatment each patient of a trial receives, one patient at a time, so that nobody chooses it and nobody guesses the next one.
//!
//! `trial-draw announce <plan> <folder of the pharmacy>`: before the block of the plan. Gives what to publish
//! `trial-draw start    <plan> <folder of the pharmacy> <fingerprint> <headers>`: once the block is there
//! `trial-draw next     <plan> <folder of the pharmacy> <hospital> <patient>`: the arm of the patient who has just said yes
//! `trial-draw check    <plan> <secret> <fingerprint> <headers> <register> [<seal>]`: for anybody, once the trial is over
//! The headers are one a line, in hexadecimal, from the first block of the network, as `getblockheader <hash> false` gives them.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::BlockHash;

#[path = "../../consensus/shared/checked_chain.rs"]
mod checked_chain;
#[path = "../../consensus/shared/command_line.rs"]
mod command_line;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/hidden_draw.rs"]
mod hidden_draw;
#[cfg(test)]
#[path = "../shared/hidden_draw_tests.rs"]
mod hidden_draw_tests;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[path = "../shared/plan_lines.rs"]
mod plan_lines;
#[cfg(test)]
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
mod trial;
use counted::counted;

use checked_chain::{CheckedChain, block_of_the_draw, now, parameters_of, read_headers};
use hidden_draw::Secret;
use new_file::NewFile;
use trial::{Entry, Plan, Register, give_next_place, read_register};

const USAGE: &str = "usage: trial-draw announce <plan> <folder of the pharmacy>
       trial-draw start    <plan> <folder of the pharmacy> <fingerprint> <headers>
       trial-draw next     <plan> <folder of the pharmacy> <hospital> <patient>
       trial-draw check    <plan> <secret> <fingerprint> <headers> <register> [<seal>]";
/// In the folder of the pharmacy.
const SECRET: &str = "secret";
const REGISTER: &str = "register.csv";

fn main() -> ExitCode {
    command_line::ended("trial-draw", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let answer = match arguments.as_slice() {
        ["announce", plan, pharmacy] => announce(&read_plan(plan)?, Path::new(pharmacy))?,
        ["start", plan, pharmacy, fingerprint, headers] => {
            start(&read_plan(plan)?, Path::new(pharmacy), fingerprint, Path::new(headers))?
        }
        ["next", plan, pharmacy, hospital, patient] => {
            let (plan, pharmacy) = (read_plan(plan)?, Path::new(pharmacy));
            let (secret, file) = (Secret::read(&pharmacy.join(SECRET))?, pharmacy.join(REGISTER));
            let entry = give_next_place(&file, &plan, &secret, hospital, patient)?;
            let Entry { hospital, place, patient, arm, seal } = entry;
            format!("{hospital}, place {place}, {patient}: {arm}\n{seal} is the seal of this line")
        }
        ["check", plan, secret, fingerprint, headers, register, seal @ ..] if seal.len() < 2 => {
            let given = Given {
                plan: &read_plan(plan)?,
                secret: Path::new(secret),
                fingerprint,
                headers: Path::new(headers),
                register: Path::new(register),
            };
            check(&given, seal.first().copied())?
        }
        _ => return Err(USAGE.into()),
    };
    Ok(writeln!(command_line::screen(), "{answer}")?)
}

fn announce(plan: &Plan, pharmacy: &Path) -> Result<String, String> {
    fs::create_dir_all(pharmacy).map_err(|error| format!("{}: {error}", pharmacy.display()))?;
    let secret = pharmacy.join(SECRET);
    let announcement = plan.announcement(&Secret::make(&secret)?);
    let fingerprint = announcement.fingerprint();
    Ok(format!(
        "{}: whoever recruits patients must not see it\n{announcement}\n{fingerprint} is the fingerprint to publish",
        secret.display()
    ))
}

/// Writes a register without a patient, that nothing begins again.
fn start(plan: &Plan, pharmacy: &Path, announced: &str, headers: &Path) -> Result<String, String> {
    let secret = Secret::read(&pharmacy.join(SECRET))?;
    let register = Register::start(plan, &secret, announced, block_of(plan, headers)?)?;
    let written = NewFile::create(&pharmacy.join(REGISTER)).and_then(|mut new| {
        new.write_all(register.to_string().as_bytes())?;
        new.keep()
    });
    written.map_err(|error| error.to_string())?;
    let (hospitals, places) = (plan.hospitals.len(), plan.places);
    let block = format!("block {}: {}", plan.block, register.block);
    Ok(format!("{block}\n{}, {} in each", counted(hospitals, "hospital"), counted(places, "place")))
}

/// The block of the plan, in the whole chain, with all its work: a few headers made for this trial are refused.
fn block_of(plan: &Plan, headers: &Path) -> Result<BlockHash, String> {
    let (headers, network) = (read_headers(headers)?, parameters_of(&plan.network)?);
    let chain = CheckedChain::check_whole(headers, network, now()?)?;
    block_of_the_draw(&chain, plan.block)
}

/// What everybody has once the trial is over.
struct Given<'files> {
    plan: &'files Plan,
    secret: &'files Path,
    fingerprint: &'files str,
    headers: &'files Path,
    register: &'files Path,
}

fn check(given: &Given, seal: Option<&str>) -> Result<String, String> {
    let secret = Secret::read(given.secret)?;
    given.plan.announcement(&secret).check(given.fingerprint)?;
    let register = read_register(given.register, given.plan, &secret)?;
    if register.block != block_of(given.plan, given.headers)? {
        return Err("this register was drawn from another block".to_owned());
    }
    let patients = register.entries.len();
    let mut lines =
        vec![format!("{}, each in the arm that the draw gives", counted(patients, "patient"))];
    for ((hospital, arm), count) in register.counts() {
        lines.push(format!("{hospital}, {arm}: {count}"));
    }
    if let Some(seal) = seal {
        let covered = register
            .lines_under(seal)
            .ok_or("no line has this seal: the register was written again, or it is another one")?;
        lines.push(format!("this seal answers for the first {}", counted(covered, "patient")));
    }
    Ok(lines.join("\n"))
}

fn read_plan(file: &str) -> Result<Plan, String> {
    let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    Plan::read(&text).map_err(|why| format!("{file}: {why}"))
}
