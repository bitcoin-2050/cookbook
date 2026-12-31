//! Compresses files with the whole processor, and opens them again. The files that you give stay where they are.
//!
//! `compress-files pack 9 <file>…`, then `compress-files open <file.zst>…`. The `zstd` program opens them too.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_zstd::CompressionLevel;

#[path = "../shared/command.rs"]
mod command;
mod files;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;

use command::{for_each, if_damaged, run, say};
use files::{open, pack};

const USAGE: &str = "usage: compress-files pack <level> <file>… | open <file.zst>…";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, level, files @ ..] if action == "pack" && !files.is_empty() => {
            let level = level_of(&level.to_string_lossy())?;
            for_each(files, |file| {
                let packed = pack(Path::new(file), level)?;
                let (before, after) = (fs::metadata(file)?.len(), fs::metadata(&packed)?.len());
                say(format!("{}: {after} bytes instead of {before}", packed.display()));
                Ok(())
            })
        }
        [action, files @ ..] if action == "open" && !files.is_empty() => for_each(files, |file| {
            say(open(Path::new(file)).map_err(if_damaged)?.display());
            Ok(())
        }),
        _ => Err(USAGE.into()),
    })
}

fn level_of(text: &str) -> Result<CompressionLevel, String> {
    let level = text.parse().map_err(|_| format!("{text}: a level is a number, such as 9"))?;
    CompressionLevel::new(level).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests;
