//! Puts a folder of files in one, and takes any of them out without opening the others: the pictures of a game, the tiles of a map.
//!
//! `many-files-in-one make <folder> <pack.zst>`, then `list <pack.zst>` or `take <pack.zst> <name> <new file>`.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, ErrorKind, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
mod pack;
use counted::counted;

use command::{if_damaged, output, run, say};
use new_file::{NewFile, is_inside, named};
use pack::{Made, Pack, make};

const USAGE: &str =
    "usage: many-files-in-one make <folder> <pack> | list <pack> | take <pack> <name> <new file>";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        match arguments {
            [action, folder, pack] if action == "make" => {
                let (folder, pack) = (Path::new(folder), Path::new(pack));
                let Made { entries, empty_folders } = make_file(folder, pack)?;
                say(format!("{}: {}", pack.display(), counted(entries.len(), "file")));
                for name in empty_folders {
                    let place = folder.join(name);
                    say(format!("{}: an empty folder, it is not in the pack", place.display()));
                }
            }
            [action, pack] if action == "list" => {
                let mut output = output();
                for entry in open(Path::new(pack))?.entries {
                    writeln!(output, "{:>10} {}", entry.bytes, entry.name)?;
                }
                output.flush()?;
            }
            [action, pack, name, copy] if action == "take" => {
                let pack = Path::new(pack);
                let mut opened = open(pack)?;
                let mut file = NewFile::create(Path::new(copy))?;
                let taken = opened.take(&name.to_string_lossy(), &mut file);
                taken.map_err(|error| blame(pack, error))?;
                file.keep()?;
            }
            _ => {
                return Err(USAGE.into());
            }
        }
        Ok(())
    })
}

fn make_file(folder: &Path, pack: &Path) -> io::Result<Made> {
    if is_inside(pack, folder)? {
        let itself = "the pack would hold itself: put it outside of the folder";
        return Err(named(pack, &io::Error::other(itself)));
    }
    let mut file = BufWriter::new(NewFile::create(pack)?);
    let made = make(folder, &mut file)?;
    file.into_inner().map_err(|error| named(pack, error.error()))?.keep()?;
    Ok(made)
}

fn open(pack: &Path) -> io::Result<Pack<BufReader<File>>> {
    let file = File::open(pack).map_err(|error| named(pack, &error))?;
    Pack::open(BufReader::new(file)).map_err(|error| named(pack, &error))
}

/// A damaged pack is named. When the disk is full, it has done nothing wrong.
fn blame(pack: &Path, error: io::Error) -> io::Error {
    if error.kind() == ErrorKind::InvalidData { named(pack, &if_damaged(error)) } else { error }
}

#[cfg(test)]
mod tests;
