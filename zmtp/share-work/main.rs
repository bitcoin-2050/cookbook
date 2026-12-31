//! Shares a folder of files between several machines, that each run a command on them: photos to shrink, films to convert.
//!
//! `share-work try`: one photo, a helper, and somebody who holds the cable between them
//! `share-work new-key <folder> <machine>`: once for each machine that helps
//! `share-work give <address> <folder of the keys> <folder of the files> <folder of the results> <ending of the results>`
//! `share-work help <address> <key> <command> …`: IN and OUT stand for the two files

extern crate alloc;

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

#[path = "../shared/again.rs"]
mod again;
#[path = "../shared/command_line.rs"]
mod command_line;
mod demo;
mod giver;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod helper;
#[path = "../shared/intruder.rs"]
mod intruder;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/link.rs"]
mod link;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/session.rs"]
mod session;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use command_line::{note, print, warn};
use giver::{Folder, share};
use helper::{IN, OUT, OwnFolder, help, run as run_command, with_the_files};
use link::{listen_on, new_key_for};

const USAGE: &str = "give try, or new-key <folder> <machine>, or give <address> <folder of the keys> <files> <results> <ending>, \
                     or help <address> <key> <command> …, with IN and OUT for the two files";

fn main() -> ExitCode {
    command_line::run("share-work", USAGE, run)
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["try"] => demo::play()?.iter().for_each(print),
        ["new-key", folder, machine] => print(new_key_for(folder, machine)?),
        ["give", address, keys, files, results, ending] => {
            let keys = Path::new(keys);
            let folder = Folder::open(Path::new(files), Path::new(results), ending)?;
            print(format_args!("files to share: {}", folder.left()?));
            if !folder.aside.is_empty() {
                print(format_args!("left aside, they are not files: {}", folder.aside.join(", ")));
            }
            if !folder.hidden.is_empty() {
                print(format_args!("left aside, they are hidden: {}", folder.hidden.join(", ")));
            }
            let line = giver::line(Arc::new(note));
            let summary = share(&line, listen_on(address, keys)?, keys, folder)?;
            print(format_args!("done: {}, failed: {}", summary.done, summary.failed.len()));
            if !summary.failed.is_empty() {
                return Err(told_at_the_end(&summary.failed).into());
            }
        }
        ["help", address, key, command @ ..] if !command.is_empty() => {
            for word in [IN, OUT] {
                if command.iter().all(|argument| with_the_files(argument, "", "") == **argument) {
                    return Err(
                        format!("the command must say {word}: {}", command.join(" ")).into()
                    );
                }
            }
            let folder = OwnFolder::new(&std::env::temp_dir())?;
            let line = giver::line(Arc::new(warn));
            let work = |input: &Path, output: &Path| run_command(command, input, output);
            let helped = help(&line, address, Path::new(key), &folder.path, work);
            drop(folder);
            print(format_args!("files done here: {}", helped?));
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// The reason was said at each try, and four thousand lines have gone by since.
fn told_at_the_end(failed: &BTreeMap<String, String>) -> String {
    let lines = failed.iter().map(|(file, reason)| format!("no result for {file}: {reason}"));
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests;
