//! Shares the old logs between several servers: each keeps some weeks and deletes the others, and all keep the last days.
//!
//! `keep-logs <folder> <share>` says what this server can do without. The share is `4:0,1`: of four parts, the first two.
//! `keep-logs <folder> <share> show < <logs>`, on another server: of these logs, those that it has and keeps, each with its size and its
//! fingerprint.
//! `keep-logs <folder> <share> delete <list>…`, back on the first one: deletes what two of the others have shown that they keep. Each list
//! is what one server showed. `keep-my-logs.sh` does all this every night.

use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "../shared/command_line.rs"]
mod command_line;
mod share;
#[path = "../shared/shares.rs"]
mod shares;

use command_line::{print, warn};
use share::{
    COPIES_ELSEWHERE, Content, Others, count_without_a_day, day_number, logs_of_others, shown,
};
use shares::read_share;

const USAGE: &str = "give the folder and the share, such as 4:0,1, then show, or delete and the lists of the other servers";
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

fn main() -> ExitCode {
    command_line::ended("keep-logs", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        [folder, share] => {
            let unread = count_without_a_day(Path::new(folder))?;
            if unread > 0 {
                warn(format_args!(
                    "{folder}: files: {unread}, and none has its day before `.log`, as in shop-2026-07-14.log"
                ));
            }
            for log in logs_of_others(Path::new(folder), &read_share(share)?, today()?)? {
                print(log.display());
            }
        }
        [folder, share, "show"] => {
            let logs = io::read_to_string(io::stdin())?;
            for line in shown(Path::new(folder), &read_share(share)?, &logs)? {
                print(line);
            }
        }
        [folder, share, "delete", lists @ ..] => {
            let logs = logs_of_others(Path::new(folder), &read_share(share)?, today()?)?;
            delete(&logs, &Others::read(lists)?)?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// Only what is whole elsewhere. The others stay, and each is told.
fn delete(logs: &[PathBuf], others: &Others) -> Result<(), Box<dyn Error>> {
    let mut missing = 0;
    for log in logs {
        let named = |error: io::Error| format!("{}: {error}", log.display());
        let name = log.file_name().unwrap_or_default().to_string_lossy();
        let content = Content::of(log).map_err(named)?;
        let count = others.count_of(&name, &content);
        if count >= COPIES_ELSEWHERE {
            fs::remove_file(log).map_err(named)?;
            print(log.display());
            continue;
        }
        missing += 1;
        warn(format_args!("{}: not deleted, kept by {count} of the others", log.display()));
        for (list, bytes) in others.who_differ(&name, &content) {
            warn(format_args!(
                "    {list}: another content, {bytes} bytes there and {} here",
                content.bytes
            ));
        }
    }
    if missing > 0 {
        let words = "logs that two others should keep, and do not";
        return Err(format!("{words}: {missing}").into());
    }
    Ok(())
}

fn today() -> Result<u32, Box<dyn Error>> {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / SECONDS_PER_DAY;
    Ok(day_number(1970, 1, 1) + u32::try_from(since_1970)?)
}

#[cfg(test)]
mod tests;
