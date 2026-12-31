//! Decides whether a program may be put online: a policy says who must agree, and each of them signs the file.
//!
//! `release-gate key <name>` makes the two keys of a person. `release-gate explain <folder>` says what the policy of that folder means.
//! `release-gate hash <file>` shows the letters that people compare before they sign. `release-gate sign <name> <file> <project> <number>`
//! signs a release. `release-gate allow <folder> <file> <project> <number> [<copy>]` looks for the signatures beside the file, and says yes or
//! no. With a yes, the copy holds what was judged: publish it. `allow-once` never says yes twice to the same one: for an order.
//!
//! The folder of the gate holds `policy.txt`, and `<name>.public` for each person.

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_primitives::hex;

#[path = "../shared/command.rs"]
mod command;
mod gate;
#[path = "../../block-files/shared/given_files.rs"]
mod given_files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod policy;
mod release;
use gate::{Gate, allow_once, decide, publish, signature_file};
use policy::{Way, check_name};
use release::{Release, make_key, read_secret_key, sha256_of, write_new};

fn main() -> ExitCode {
    command::run(|words| {
        let (said, code) = match words {
            ["key", name] => {
                check_name(name)?;
                make_key(name)?;
                (format!("keep {name}.secret for you, give {name}.public"), ExitCode::SUCCESS)
            }
            ["explain", folder] => (explain(&Gate::open(folder)?.policy)?, ExitCode::SUCCESS),
            ["hash", file] => (hex::encode(&sha256_of(file)?), ExitCode::SUCCESS),
            ["sign", name, file, project, number] => {
                let release = Release::of_file(file, project, number)?;
                let signature = release.sign(&read_secret_key(&format!("{name}.secret"))?)?;
                write_new(&signature_file(file, &release, name), &signature)?;
                (format!("you signed {release}"), ExitCode::SUCCESS)
            }
            ["allow", folder, file, project, number] => {
                in_words(decide(folder, file, &Release::of_file(file, project, number)?, now()?)?)
            }
            ["allow", folder, file, project, number, copy] => {
                let release = Release::of_file(file, project, number)?;
                in_words(publish(folder, file, &release, Path::new(copy), now()?)?)
            }
            ["allow-once", folder, file, project, number, copy] => {
                let release = Release::of_file(file, project, number)?;
                in_words(allow_once(folder, file, &release, Path::new(copy), now()?)?)
            }
            _ => {
                return Err("usage: release-gate key <name> | explain <folder> | hash <file> \
                            | sign <name> <file> <project> <number> \
                            | allow <folder> <file> <project> <number> [<copy>] \
                            | allow-once <folder> <file> <project> <number> <copy>"
                    .into());
            }
        };
        writeln!(command::screen(), "{said}")?;
        Ok(code)
    })
}

fn now() -> Result<i64, Box<dyn Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs().try_into()?)
}

fn in_words(decision: Result<String, String>) -> (String, ExitCode) {
    match decision {
        Ok(line) => (format!("yes: {line}"), ExitCode::SUCCESS),
        Err(refusal) => (format!("NO: {refusal}"), ExitCode::FAILURE),
    }
}

/// Each line, then the smallest groups of people that it lets through.
fn explain(policy: &[Way]) -> Result<String, Box<dyn Error>> {
    let mut lines = Vec::new();
    for way in policy {
        lines.push(way.line.clone());
        for group in way.groups_that_say_yes()? {
            lines.push(format!("    {}", group.join(" + ")));
        }
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests;
