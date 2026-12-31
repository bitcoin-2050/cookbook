//! Makes an archive of raw Bitcoin blocks smaller, and gives each block back to the byte.
//!
//! `block-archive pack <folder>` replaces each `.raw` by a `.packed`; `block-archive unpack <folder>` undoes it.

use std::path::Path;
use std::process::ExitCode;

#[path = "../../zstd/shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod pack;
#[path = "../shared/whole_block.rs"]
mod whole_block;

use command::{Outcome, for_each, run, say};
use new_file::{hold, remove_abandoned};
use pack::{HoldsTheSame, Rewrite, files_ending_in, pack, replace, unpack};

const USAGE: &str = "usage: block-archive pack|unpack <folder>";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, folder] if action == "pack" => pack_all(Path::new(folder)),
        [action, folder] if action == "unpack" => unpack_all(Path::new(folder)),
        _ => Err(USAGE.into()),
    })
}

fn pack_all(folder: &Path) -> Outcome {
    replace_all(folder, ("raw", "packed"), pack, |block, record| Ok(unpack(record)? == block))
}

/// Compares the blocks, and not the packed bytes: in ten years, another version of the compressor packs the same block in another way.
fn unpack_all(folder: &Path) -> Outcome {
    replace_all(folder, ("packed", "raw"), unpack, |record, block| Ok(unpack(record)? == block))
}

/// One file at a time, so that a nearly full disk needs room for one block. A bad one is named, stays as it is, and does not stop the others.
fn replace_all(
    folder: &Path,
    (from, to): (&str, &str),
    rewrite: Rewrite,
    holds_the_same: HoldsTheSame,
) -> Outcome {
    if files_ending_in(folder, from)?.is_empty() {
        return Err(format!("{}: no file ends in .{from}", folder.display()).into());
    }
    // One that packs and another that unpacks would each remove what the other has just made.
    let _alone = hold(&folder.join(".lock"))?;
    remove_abandoned(folder)?;
    let sources = files_ending_in(folder, from)?;
    let (mut bytes_before, mut bytes_after) = (0, 0);
    let done = for_each(sources, |source| {
        let (before, after) = replace(&source, to, rewrite, holds_the_same)?;
        say(format!("{}: {before} -> {after} bytes", source.display()));
        bytes_before += before;
        bytes_after += after;
        Ok(())
    });
    say(format!("total: {bytes_before} -> {bytes_after} bytes"));
    if bytes_before > bytes_after {
        let saved = bytes_before - bytes_after;
        say(format!("saved: {saved} bytes, {:.1} %", 100.0 * saved as f64 / bytes_before as f64));
    }
    done
}

#[cfg(test)]
mod tests;
