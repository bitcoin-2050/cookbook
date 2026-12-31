//! Prints the lines that it never saw before, today or any other day. The recipe is in `seen.rs`.
//!
//! `seen-before <folder> [file]`, or behind another program: `… | seen-before <folder>`. With `--look` in front, nothing is remembered.
//! `seen-before --once <folder> <event> <program>…` runs a program the first time that this event comes. `--go-back <folder>` after a
//! damage. `--secret <file>` before all this: whoever copies the folder does not learn which numbers are in it.

use std::error::Error;
use std::fs::File;
use std::io::{self, BufWriter, Read};
use std::path::Path;
use std::process::{Command, ExitCode};

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod secret;
mod seen;
#[path = "../shared/things.rs"]
mod things;
use counted::one_or_many;

use seen::{KEPT, Memory, Seen, once_in_turn};
use things::{NotOpened, Things};

const USAGE: &str = "usage: seen-before [--secret <file>] [--look] <folder> [file] | [--secret <file>] --once <folder> <event> <program>… \
                     | --go-back <folder>";
const SECRET: &str = "--secret";
/// `--once <folder> <event> <program>`. The words that follow are those of this program, and may be empty.
const MOST_OWN_WORDS: usize = 4;

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words_as_they_are()?;
    let (secret, words) = match words.as_slice() {
        [option, file, words @ ..] if option == SECRET => (Some(file), words),
        words => (None, words),
    };
    command::refuse_an_empty_one(secret.map(std::slice::from_ref).unwrap_or_default())?;
    command::refuse_an_empty_one(&words[..words.len().min(MOST_OWN_WORDS)])?;
    let secret = secret.map(Path::new);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        // Taken for a folder, it would make one.
        ["--help" | "-h", ..] => command::say(USAGE),
        ["--go-back", folder] => {
            let things = Things::open_before_the_damage(Path::new(folder), KEPT);
            let count = things.and_then(|things| seen::count_in(&things));
            let count = count.map_err(|error| what_to_do(folder, &error))?;
            command::say(format!(
                "{} will come out again",
                one_or_many(
                    count,
                    "line is known: those seen after it",
                    "lines are known: those seen after them"
                )
            ))
        }
        ["--once", folder, event, program, its_words @ ..] => {
            let turns = format!("{folder}.turns");
            let seen = || Ok(Box::new(open(folder, secret)?));
            let is_first = once_in_turn(Path::new(&turns), seen, event.as_bytes(), || {
                run_program(program, its_words)
            })?;
            if !is_first {
                eprintln!("{event}: it came before, nothing was done");
            }
            Ok(())
        }
        ["--look", folder, file @ ..] => pass(folder, secret, file, Memory::OnlyLook),
        [folder, file @ ..] => pass(folder, secret, file, Memory::Remember),
        [] => Err(USAGE.into()),
    }
}

fn pass(
    folder: &str,
    secret: Option<&Path>,
    file: &[&str],
    memory: Memory,
) -> Result<(), Box<dyn Error>> {
    let input: Box<dyn Read> = match file {
        [] => Box::new(io::stdin().lock()),
        [file] => Box::new(File::open(file).map_err(|error| format!("{file}: {error}"))?),
        _ => return Err(USAGE.into()),
    };
    let mut seen = open(folder, secret)?;
    let mut output = BufWriter::new(io::stdout().lock());
    let count = seen.pass_new_lines(input, &mut output, memory)?;
    eprintln!("{count} new, {} known in all", seen::count_in(&seen.things)?);
    Ok(())
}

fn open(folder: &str, secret: Option<&Path>) -> Result<Seen, String> {
    let seen = match secret {
        Some(file) => Seen::open_or_make_with_secret(Path::new(folder), file),
        None => Seen::open_or_make(Path::new(folder)),
    };
    seen.map_err(|error| what_to_do(folder, &error))
}

fn run_program(program: &str, its_words: &[&str]) -> Result<(), Box<dyn Error>> {
    let status = Command::new(program).args(its_words).status();
    let status = status.map_err(|error| format!("{program}: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program}: {status}").into()) }
}

fn what_to_do(folder: &str, error: &NotOpened) -> String {
    match error {
        NotOpened::Damaged { .. } => format!(
            "{folder}: a file is damaged or missing, and the lines seen last cannot be read. Nothing was changed. Put back your last \
             copy of the folder, or run `seen-before --go-back {folder}`: the lines that are forgotten will come out a second time"
        ),
        NotOpened::NoWayBack(reason) => format!(
            "{folder}: a file is damaged or missing, and no line can be read. Nothing was changed. Put back your last copy of the folder, \
             or give a new folder: the lines that it does not know will come out a second time ({reason})"
        ),
        other => format!("{folder}: {other}"),
    }
}

#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[cfg(test)]
mod tests;
