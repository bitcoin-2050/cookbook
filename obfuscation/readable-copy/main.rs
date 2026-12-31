//! Makes a readable copy of the block files of a Bitcoin node, whose bytes are masked on the disk.
//!
//! `readable-copy <folder blocks of the node> <folder of the copies>`. The files of the node are only read. Run it again: it copies what is new.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod readable;
use counted::counted;

use command::{for_each, run, say};
use new_file::{named, remove_abandoned};
use readable::{block_files, copy_if_new, key_of};

const USAGE: &str = "usage: readable-copy <folder blocks of a node> <folder of the copies>";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let [blocks, copies] = arguments else {
            return Err(USAGE.into());
        };
        let (blocks, copies) = (Path::new(blocks), Path::new(copies));
        let files = block_files(blocks)?;
        let key = key_of(blocks)?;
        fs::create_dir_all(copies).map_err(|error| named(copies, &error))?;
        remove_abandoned(copies)?;
        for_each(files, |file| {
            let name = file.file_name().unwrap_or_default();
            let line = match copy_if_new(&file, &copies.join(name), key)? {
                Some(copied) => {
                    format!("{}, {} bytes", counted(copied.blocks, "block"), copied.bytes)
                }
                None => "nothing new".to_owned(),
            };
            say(format!("{}: {line}", name.display()));
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests;
