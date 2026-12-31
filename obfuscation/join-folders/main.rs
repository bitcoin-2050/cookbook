//! Brings the masked files of one folder into another that has a key of its own: two servers that become one, or a new key for old files.
//!
//! `join-folders <from> <into>`. The files of the first folder are only read: remove them yourself, once you have looked at the second. With `--move`
//! before the two names, each goes away once its copy was read again. Files of which nobody can tell whether they are masked stay, and are named: with
//! `--masked`, you say that they are.

use std::path::Path;
use std::process::ExitCode;

#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod join;
#[path = "../shared/key.rs"]
mod key;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;

use command::{run, say, tell};
use join::{Originals, join, join_as_masked};

const USAGE: &str = "usage: join-folders [--move] [--masked] <from> <into>";
const MOVE: &str = "--move";
const MASKED: &str = "--masked";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let (options, folders): (Vec<_>, Vec<_>) =
            arguments.iter().partition(|word| word.as_encoded_bytes().starts_with(b"--"));
        let [from, into] = folders.as_slice() else { return Err(USAGE.into()) };
        if options.iter().any(|option| *option != MOVE && *option != MASKED) {
            return Err(USAGE.into());
        }
        let has = |wanted: &str| options.iter().any(|option| *option == wanted);
        let originals = if has(MOVE) { Originals::Remove } else { Originals::Keep };
        let join = if has(MASKED) { join_as_masked } else { join };
        let joined = join(Path::new(from), Path::new(into), originals)?;
        say(&joined);
        joined.left_out.iter().for_each(tell);
        // Nobody removes the first folder thinking that everything is in the second.
        if joined.left_out.is_empty() {
            Ok(())
        } else {
            Err("the first folder is still needed".into())
        }
    })
}

#[cfg(test)]
mod tests;
