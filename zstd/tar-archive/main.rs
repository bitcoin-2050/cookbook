//! Makes a `.tar.zst` of a folder, lists it, and takes out all of it or a part, without the `tar` program.
//!
//! `tar-archive create <folder> <archive.tar.zst>`
//! `tar-archive list <archive.tar.zst>`
//! `tar-archive extract <archive.tar.zst> <new folder> [<name>]`: everything, or this file or folder alone

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

mod archive;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
use counted::one_or_many;

use archive::{create, extract, list};
use command::{output, run, say};

const USAGE: &str = "usage: tar-archive create <folder> <archive> | list <archive> | extract <archive> <new folder> [<name>]";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        match arguments {
            [action, folder, archive] if action == "create" => {
                create(Path::new(folder), Path::new(archive))?;
                say(format!("{}: made", Path::new(archive).display()));
            }
            [action, archive] if action == "list" => {
                let mut output = output();
                for (bytes, name) in list(Path::new(archive))? {
                    writeln!(output, "{bytes:>10} {}", name.display())?;
                }
                output.flush()?;
            }
            [action, archive, folder, name @ ..] if action == "extract" && name.len() < 2 => {
                let name = name.first().map_or(Path::new(""), Path::new); // nothing: everything
                let extracted = extract(Path::new(archive), Path::new(folder), name)?;
                let folder = Path::new(folder).display();
                say(format!(
                    "{folder}: {}",
                    one_or_many(extracted.count, "file or folder", "files and folders")
                ));
                for path in extracted.left_out {
                    say(format!("{}: a pipe or a device, it is left out", path.display()));
                }
            }
            _ => {
                return Err(USAGE.into());
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
