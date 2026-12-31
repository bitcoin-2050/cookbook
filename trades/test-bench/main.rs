//! test-bench: what each part measured at the end of the line, how many times it was tried, and with which limits, for those who receive it.
//!
//! test-bench new-keys <bench>                                   `bench-3.secret`, for the bench, and `bench-3.public`, for everybody else
//! test-bench limits  <register> <bench> <limits.csv>            at the start of each shift, and when they change
//! test-bench record  <register> <bench> <part> <measure=1.4>…   a try. Ends with 1 when the part is bad
//! test-bench close   <register> <bench.secret>                  at the end of the shift. Gives its seal, for whoever receives the parts
//! test-bench part    <register> <bench.public> <part> [seal]    every try of a part
//! test-bench inquire <register> <bench.public> [seal]           every page, the parts that were tried again, and the limits that changed

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_primitives::hex;

mod bench;
#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/day_book.rs"]
mod day_book;
#[cfg(test)]
#[path = "../shared/day_book_tests.rs"]
mod day_book_tests;
#[path = "../shared/evening.rs"]
mod evening;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
#[cfg(all(test, unix))]
#[path = "../shared/little_room.rs"]
mod little_room;
#[path = "../shared/seal.rs"]
mod seal;
#[path = "../shared/signed_pages.rs"]
mod signed_pages;
#[cfg(test)]
#[path = "../shared/signed_pages_tests.rs"]
mod signed_pages_tests;
#[cfg(test)]
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/whole_lines.rs"]
mod whole_lines;
#[cfg(test)]
#[path = "../shared/workshop.rs"]
mod workshop;

use bench::{Bench, Finding, Limits, Measures, Try};
use clock::now_seconds;
use counted::counted;
use evening::last_seal_again;
use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use seal::seal_from;

const USAGE: &str = "usage: test-bench new-keys <bench>
       test-bench limits  <register> <bench> <limits.csv>
       test-bench record  <register> <bench> <part> <measure=1.4>…
       test-bench close   <register> <bench.secret>
       test-bench part    <register> <bench.public> <part> [seal, or the file where it is]
       test-bench inquire <register> <bench.public> [seal, or the file where it is]";

fn main() -> ExitCode {
    command::answer(run)
}

/// Opens the register, and shows the half of a line that was behind it: a try may have been in it.
fn open(register: &str, bench: &str) -> Result<Bench, String> {
    let bench = Bench::open(Path::new(register), bench)?;
    evening::tell_half_a_line(bench.half_line());
    Ok(bench)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        ["new-keys", bench] => {
            keygen(Path::new(&format!("{bench}.secret")), Path::new(&format!("{bench}.public")))
        }
        ["limits", register, bench, table] => {
            let text = fs::read_to_string(table).map_err(|error| format!("{table}: {error}"))?;
            let limits = Limits::read_table(&text).map_err(|why| format!("{table}, {why}"))?;
            let told = format!("in force: {limits}");
            open(register, bench)?.set_limits(now_seconds()?, limits)?;
            Ok(told)
        }
        ["record", register, bench, part, ref measures @ ..] => {
            let measures = Measures::read(measures.iter().copied())?;
            let mut bench = open(register, bench)?;
            let faults = bench.record(now_seconds()?, part, &measures)?;
            if faults.is_empty() {
                Ok(format!("{part}: good"))
            } else {
                Err(format!("{part}: BAD, {}", faults.join(", ")).into())
            }
        }
        ["close", register, secret] => {
            let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
            let name = name_of_key(secret)?;
            let seal = open(register, &name)?.close_shift(&key)?;
            let public = key.public_key().to_bytes();
            let again = || {
                last_seal_again(
                    &mut io::stdout(),
                    Path::new(register),
                    &name,
                    &public,
                    "nothing was tried",
                )
            };
            Ok(hex::encode(&seal.ok_or_else(again)?))
        }
        ["part", register, public, part, ref seal @ ..] if seal.len() < 2 => {
            let finding = read(register, public, seal.first().copied())?;
            answer(story_of(&finding, part), &finding)
        }
        ["inquire", register, public, ref seal @ ..] if seal.len() < 2 => {
            let finding = read(register, public, seal.first().copied())?;
            answer(told(&finding), &finding)
        }
        _ => Err(USAGE.into()),
    }
}

fn read(register: &str, public: &str, seal: Option<&str>) -> Result<Finding, String> {
    let kept = seal.map(seal_from).transpose()?;
    let (bench, key) = (name_of_key(public)?, read_public_key(Path::new(public))?);
    Finding::read(Path::new(register), &bench, &key, kept.as_ref())
}

/// `keys/bench-3.public` is the key of `bench-3`.
fn name_of_key(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    name.map(str::to_owned).ok_or_else(|| format!("{path}: this is no name of a key"))
}

/// A page that cannot be believed is always told: what is missing from the answer may be in it.
fn answer(mut lines: Vec<String>, finding: &Finding) -> Result<String, Box<dyn Error>> {
    lines.extend(finding.faults.iter().cloned());
    let told = lines.join("\n");
    if finding.faults.is_empty() { Ok(told) } else { Err(told.into()) }
}

fn story_of(finding: &Finding, part: &str) -> Vec<String> {
    let tries = finding.tries_of(part);
    let Some(last) = tries.last() else {
        let is_sure = finding.faults.is_empty();
        let answer =
            if is_sure { "was never on this bench" } else { "is in no page that can be read" };
        return vec![format!("{part} {answer}")];
    };
    let mut lines: Vec<String> = tries.iter().map(|one| line_of(one)).collect();
    let answer = if last.is_good() { "good" } else { "BAD" };
    lines.push(format!("{part}: {answer}, on the bench {}", counted(tries.len() as u64, "time")));
    lines
}

fn line_of(one: &Try) -> String {
    let Try { time, page, measures, limits, faults, .. } = one;
    let answer = if one.is_good() {
        format!("good, for {limits}")
    } else {
        format!("BAD, {}", faults.join(", "))
    };
    format!("{time}, page {page}: {measures}: {answer}")
}

fn told(finding: &Finding) -> Vec<String> {
    let parts = finding.parts();
    let mut lines = vec![format!(
        "{} read, {}: {} good at once, {} after several tries, {} bad",
        counted(finding.good_pages, "good page"),
        counted(parts.count() as u64, "part"),
        parts.good_at_once,
        parts.good_in_the_end.len(),
        parts.bad.len()
    )];
    let again = parts.good_in_the_end.iter();
    lines.extend(again.map(|(part, count)| format!("{part} was good at its try number {count}")));
    lines.extend(parts.bad.iter().map(|part| format!("{part} is BAD")));
    let changes = finding.changes.iter();
    lines.extend(changes.map(|(time, limits)| format!("{time}, the limits became {limits}")));
    lines
}
