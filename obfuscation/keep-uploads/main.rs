//! Keeps the files that strangers send, masked on the disk, so that no antivirus takes one away from under your program.
//!
//! `keep-uploads add <folder> <file>…` keeps files and says their names there, which are their SHA-256; `keep-uploads take <folder> <name>
//! <new file>` gives one back. `keep-uploads find-key <folder> [<file as it was sent>]` finds a key that is lost.

use std::fs::File;
use std::path::Path;
use std::process::ExitCode;

#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key.rs"]
mod key;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod uploads;

use command::{for_each, run, say};
use key::{KEY_FILE, put_back};
use new_file::{NewFile, named};
use uploads::{Uploads, find_key};

const USAGE: &str = "usage: keep-uploads add <folder> <file>… | take <folder> <name> <new file> | find-key <folder> [<file as it was sent>]";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, folder, files @ ..] if action == "add" && !files.is_empty() => {
            let uploads = Uploads::open(Path::new(folder))?;
            for_each(files, |file| {
                let upload = File::open(file).map_err(|error| named(Path::new(file), &error))?;
                say(uploads.add(upload)?);
                Ok(())
            })
        }
        [action, folder, name, output] if action == "take" => {
            let uploads = Uploads::of_before(Path::new(folder))?;
            let mut file = NewFile::create(Path::new(output))?;
            uploads.take(&name.to_string_lossy(), &mut file)?;
            Ok(file.keep()?)
        }
        [action, folder, original @ ..] if action == "find-key" && original.len() < 2 => {
            let folder = Path::new(folder);
            put_back(folder, find_key(folder, original.first().map(Path::new))?)?;
            say(format!("{} is back", folder.join(KEY_FILE).display()));
            Ok(())
        }
        _ => Err(USAGE.into()),
    })
}

#[cfg(test)]
mod tests;
