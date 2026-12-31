//! Keeps any number of blocks in one file, a third smaller, and gives any of them back by its hash.
//!
//! `one-file add <archive> <blocks.hex>`: one block a line, in hexadecimal, as a node gives them with `getblock <hash> 0`
//! `one-file list <archive>`, and `one-file take <archive> <hash> <new file>`
//! `one-file check <archive>` reads every block, and `one-file repair <archive> [<blocks.hex>]` puts back those that the disk damaged

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::ExitCode;

mod archive;
#[path = "../shared/block_lists.rs"]
mod block_lists;
#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[path = "../shared/whole_block.rs"]
mod whole_block;

use archive::Archive;
use block_lists::for_each_block;
use command::{Outcome, output, run, say, tell};
use counted::{blocks as counted, good_ones};
use new_file::{NewFile, hold, with_ending};

const USAGE: &str = "usage: one-file add <archive> <blocks.hex> | list <archive> | check <archive>
       one-file take <archive> <hash> <new file> | repair <archive> [<blocks.hex>]";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, path, blocks] if action == "add" => {
            let mut archive = Archive::open_to_add(Path::new(path))?;
            let added = for_each_block(Path::new(blocks), |_, block| archive.add(block));
            // Those before a wrong line are kept: they are good.
            let bytes = archive.save()?;
            say(format!("{}, {bytes} bytes", counted(archive.places.len())));
            added
        }
        [action, path] if action == "list" => {
            let archive = Archive::open(Path::new(path))?;
            let mut output = output();
            for (hash, place) in archive.in_order() {
                writeln!(output, "{hash} takes {} bytes", place.length)?;
            }
            output.flush()?;
            tell_what_is_damaged(Path::new(path), &archive)
        }
        [action, path, hash, output] if action == "take" => {
            let hash = hash.to_string_lossy();
            let wanted = hash.parse().map_err(|error| format!("{hash}: {error}"))?;
            let block = Archive::open(Path::new(path))?.take(&wanted)?;
            let mut file = NewFile::create(Path::new(output))?;
            file.write_all(&block)?;
            Ok(file.keep()?)
        }
        [action, path] if action == "check" => check(Path::new(path)),
        [action, path] if action == "repair" => repair(Path::new(path), None),
        [action, path, blocks] if action == "repair" => {
            repair(Path::new(path), Some(Path::new(blocks)))
        }
        _ => Err(USAGE.into()),
    })
}

/// Without a list, only a block whose heading alone was damaged comes back.
fn repair(path: &Path, blocks: Option<&Path>) -> Outcome {
    let mut archive = Archive::open_to_add(path)?;
    let count_before = usize::try_from(archive.saved_count.unwrap_or(0))?;
    let mut repaired = archive.add_what_can_be_saved()?;
    if let Some(blocks) = blocks {
        for_each_block(blocks, |_, block| {
            repaired += usize::from(archive.repair(block)?);
            Ok(())
        })?;
    }
    archive.save()?;
    say(format!("put back: {}", counted(repaired)));
    let hole_count = archive.close_the_holes()?;
    let count = archive.places.len();
    let now = format!("the archive has {} now", counted(count));
    if count < count_before {
        let advice = "give a list that has the others";
        return Err(format!("{now}, and had {count_before}: {advice}").into());
    }
    // Nobody can say which block stood behind a damaged heading.
    if hole_count > 0 && count_before == 0 {
        say(format!("{now}: is it as many as you had?"));
    } else if hole_count > 0 {
        say(format!("{now}, and had {count_before}"));
    }
    Ok(())
}

/// Reads every block again: what the disk has damaged is found while another copy still exists.
fn check(path: &Path) -> Outcome {
    let mut archive = Archive::open(path)?;
    let blocks = archive.in_order();
    let mut damaged = 0;
    for (hash, _) in &blocks {
        if let Err(error) = archive.take(hash) {
            tell(error);
            damaged += 1;
        }
    }
    say(good_ones(blocks.len(), blocks.len() - damaged));
    tell_what_is_damaged(path, &archive)?;
    if damaged > 0 {
        Err("put them back with: one-file repair <archive> <blocks.hex>".into())
    } else {
        Ok(())
    }
}

fn tell_what_is_damaged(path: &Path, archive: &Archive) -> Outcome {
    for place in &archive.damaged {
        tell(format!("no block can be found from byte {} to {}", place.start, place.end));
    }
    if !archive.damaged.is_empty() {
        return Err(
            "the disk has damaged this archive: put the blocks back with one-file repair".into()
        );
    }
    let count = archive.places.len() as u64;
    match archive.saved_count {
        Some(before) if count < before => Err(format!(
            "this archive has {}, and had {before}: put the others back with one-file repair",
            counted(archive.places.len())
        )
        .into()),
        None if !is_being_written(path) => Err("the end of this archive is missing: a program was stopped while it added blocks, or \
                                                the file was cut. Give your blocks again with: one-file add <archive> <blocks.hex>"
            .into()),
        _ => Ok(()),
    }
}

/// Whether another program is adding blocks now: the end comes once it has finished. Any other error is no answer.
fn is_being_written(path: &Path) -> bool {
    let lock = with_ending(path, ".lock");
    // `hold` would make the file, and we only read here.
    lock.exists() && hold(&lock).is_err_and(|error| error.kind() == ErrorKind::WouldBlock)
}

#[cfg(test)]
mod tests;
