//! Compresses one of your own files at several levels, to choose with your data and not with somebody else's.
//!
//! `choose-level <file> [<MB/s that you need>]`, with a file like those that your program will compress.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod measure;

use command::{Outcome, run, say};
use measure::{LEVELS, Measure, measure, smallest_as_fast_as};

const USAGE: &str = "usage: choose-level <file> [<MB/s that you need>]";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [file] => try_levels(Path::new(file)).map(|_| ()),
        [file, speed] => {
            let speed = speed.to_string_lossy();
            let speed = speed.parse().map_err(|_| format!("{speed}: give megabytes a second"))?;
            advise(&try_levels(Path::new(file))?, speed)
        }
        _ => Err(USAGE.into()),
    })
}

fn try_levels(path: &Path) -> Result<Vec<Measure>, Box<dyn std::error::Error>> {
    let content = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if content.is_empty() {
        let advice = "it is empty: give a file like those that you will write";
        return Err(format!("{}: {advice}", path.display()).into());
    }
    say(format!("{}: {} bytes, on one thread", path.display(), content.len()));
    say("level       bytes  of the file   compress       open");
    let mut measures = Vec::new();
    for level in LEVELS {
        let measure = measure(&content, level)?;
        say(line_of(&measure, content.len()));
        measures.push(measure);
    }
    Ok(measures)
}

fn advise(measures: &[Measure], mb_per_second: f64) -> Outcome {
    let chosen = smallest_as_fast_as(measures, mb_per_second);
    let chosen = chosen.ok_or("no level is as fast: use several threads, as compress-files")?;
    say(format!("take level {}, the smallest that writes {mb_per_second} MB/s", chosen.level));
    Ok(())
}

fn line_of(measure: &Measure, content_bytes: usize) -> String {
    let share = 100.0 * measure.packed_bytes as f64 / content_bytes.max(1) as f64;
    format!(
        "{:>5} {:>11} {share:>11.1}% {:>5.0} MB/s {:>5.0} MB/s",
        measure.level,
        measure.packed_bytes,
        measure.compress_mb_per_second,
        measure.open_mb_per_second,
    )
}

#[cfg(test)]
mod tests;
