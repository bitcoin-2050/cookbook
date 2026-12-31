//! Compresses the files of a folder that nobody wrote for some days, and removes each original once its copy was read back.
//!
//! `pack-old-logs <folder> <days>`, every night, as the administrator: only they see which logs a server still has open, and those stay.
//! `pack-old-logs <folder> <days> --no-server` for a folder where no server writes.

use std::error::Error;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/held_file.rs"]
mod held_file;
mod holders;
mod logs;
#[path = "../shared/new_file.rs"]
mod new_file;

use command::{for_each, run, say};
use logs::{IfHidden, Packed, old_logs, pack, wait_for_the_other_round};
use new_file::remove_abandoned;

const ONE_DAY: Duration = Duration::from_secs(24 * 60 * 60);

const NO_SERVER: &str = "--no-server";
const USAGE: &str = "usage: pack-old-logs <folder> <days> [--no-server]";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let (folder, days, if_hidden) = match arguments {
            [folder, days] => (folder, days, IfHidden::LeaveIt),
            [folder, days, option] if option == NO_SERVER => (folder, days, IfHidden::PackIt),
            _ => return Err(USAGE.into()),
        };
        let folder = Path::new(folder);
        let written_before = days_ago(&days.to_string_lossy())?;
        let _alone = wait_for_the_other_round(folder)?;
        remove_abandoned(folder)?;
        let pack = |log: &Path, if_hidden| pack(log, if_hidden).map_err(with_advice);
        for_each(old_logs(folder, written_before)?, |log| {
            match pack(&log, if_hidden)? {
                Some(Packed { path, bytes_before, bytes_after }) => {
                    say(format!(
                        "{}: {bytes_after} bytes instead of {bytes_before}",
                        path.display()
                    ));
                }
                None if log.exists() => {
                    say(format!("{}: a program writes in it, it stays", log.display()));
                }
                None => {} // another round has packed it, and says so
            }
            Ok(())
        })?;
        Ok(())
    })
}

/// Here rather than in `logs.rs`: a program of yours has no such option.
fn with_advice(error: io::Error) -> Box<dyn Error> {
    if error.kind() != ErrorKind::ResourceBusy {
        return error.into();
    }
    format!("{error}: use sudo, or add {NO_SERVER} if nothing writes in this folder").into()
}

fn days_ago(text: &str) -> Result<SystemTime, String> {
    let days = text.parse().map_err(|_| format!("{text}: give a number of days, such as 7"))?;
    let age = ONE_DAY.checked_mul(days);
    let time = age.and_then(|age| SystemTime::now().checked_sub(age));
    time.ok_or_else(|| format!("{text}: there were not that many days"))
}

#[cfg(test)]
mod tests;
