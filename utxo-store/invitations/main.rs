//! Invitations that work once, and end after some days. The recipe is in `invitations.rs`.
//!
//! `invitations <folder> invite <name> <days>` gives a code; then `look <code>`, `accept <code>`, and `clean` once a day.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod invitations;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[path = "../shared/things.rs"]
mod things;
use counted::{counted, one_or_many};

use invitations::{Invitations, KEPT};
use things::{NotOpened, Things};

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
/// Ten years: more is a typing error.
const MOST_DAYS: u64 = 3_650;
const USAGE: &str = "usage: invitations <folder> invite <name> <days> | look <code> | accept <code> | clean | go-back";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (folder, order) = words.split_first().ok_or(USAGE)?;
    let in_words = |error| what_to_do(folder, &error);
    let open = || Invitations::open(Path::new(folder)).map_err(in_words);
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    match order {
        ["invite", name, days] => {
            let ends_at = now + SECONDS_PER_DAY * days_of(days)?;
            let invitations = Invitations::open_or_make(Path::new(folder));
            command::say(invitations.map_err(in_words)?.invite(name, ends_at)?)
        }
        ["look", code] => command::say(format!("for {}", open()?.look(code, now)?)),
        ["accept", code] => command::say(format!("welcome {}", open()?.accept(code, now)?)),
        ["clean"] => command::say(format!("{} thrown away", open()?.throw_ended_away(now)?)),
        ["go-back"] => {
            let things = Things::open_before_the_damage(Path::new(folder), KEPT);
            let count = things.map_err(in_words)?.count();
            command::say(format!("{} left", one_or_many(count, "invitation is", "invitations are")))
        }
        _ => Err(USAGE.into()),
    }
}

fn days_of(text: &str) -> Result<u64, String> {
    let days = text.parse().ok().filter(|days| (1..=MOST_DAYS).contains(days));
    days.ok_or_else(|| format!("{text}: give a number of days, from 1 to {MOST_DAYS}"))
}

fn what_to_do(folder: &str, error: &NotOpened) -> String {
    match error {
        NotOpened::Damaged { lost_steps, .. } => format!(
            "{folder}: a file is damaged or missing, and the last {} made or used cannot be read. Nothing was \
             changed. Put back your last copy of the folder, or run `invitations {folder} go-back`: the codes used last will then work \
             once more, and those made last must be sent again",
            counted(*lost_steps, "invitation")
        ),
        NotOpened::NoWayBack(reason) => format!(
            "{folder}: a file is damaged or missing, and no invitation can be read. Nothing was changed. Put back your last copy of the \
             folder: the codes used since will work once more, and those made since must be sent again ({reason})"
        ),
        other => format!("{folder}: {other}"),
    }
}

#[cfg(test)]
mod tests;
