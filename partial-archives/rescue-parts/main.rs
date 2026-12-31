//! For volunteers who each keep a part of an archive too large for one of them: says who takes which part when too few have it.
//!
//! `rescue-parts join <my file> <my name> 12`, once: of twelve parts, one is drawn for you. `12:4` takes the part 4 instead.
//! `rescue-parts look <my file> <volunteers.txt> [full]`, once a week: `full` when your disk has no room for one part more. With
//! `--week 2` behind, as if it were that week: to see the turn pass from one to another.
//! `rescue-parts have <my file> <part>`: once you copied the part that you were told to take.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/shares.rs"]
mod shares;
mod volunteer;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use command_line::print;
use volunteer::{Advice, Group, RarePart, SECONDS_PER_WEEK, Volunteer};
use whole_file::hold;

const USAGE: &str = "give join <my file> <my name> <parts>, or look <my file> <volunteers.txt> [full] [--week <number>], or have <my file> <part>";

fn main() -> ExitCode {
    command_line::ended("rescue-parts", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    // One program at a time has your file: a `have` typed while `cron` looks would be forgotten.
    match words.as_slice() {
        ["join", mine, name, parts] => {
            let mine = Path::new(mine);
            let _held = hold(mine)?;
            if mine.exists() {
                return Err(format!("{}: you have joined already", mine.display()).into());
            }
            let volunteer = Volunteer::draw(name, parts)?;
            volunteer.write(mine)?;
            print(kept_by(&volunteer));
        }
        ["look", mine, list, options @ ..] => {
            let (has_room, options) = match options {
                ["full", options @ ..] => (false, options),
                options => (true, options),
            };
            let now = match options {
                [] => now,
                ["--week", week] => start_of_week(week)?,
                _ => return Err(USAGE.into()),
            };
            let mine = Path::new(mine);
            let _held = hold(mine)?;
            look(mine, list, has_room, now)?;
        }
        ["have", mine, part] => {
            let mine = Path::new(mine);
            let _held = hold(mine)?;
            let mut volunteer = Volunteer::read(mine)?;
            let part = part.parse().map_err(|_| format!("{part}: this is not a part"))?;
            let before = volunteer.have(part, now)?;
            volunteer.write(mine)?;
            print(kept_by(&volunteer));
            if let Some(before) = before {
                print(format_args!("you may delete part {before}"));
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn start_of_week(week: &str) -> Result<u64, String> {
    let week: Option<u64> = week.parse().ok();
    week.and_then(|week| week.checked_mul(SECONDS_PER_WEEK))
        .ok_or("give the number of a week".to_owned())
}

fn look(mine: &Path, list: &str, has_room: bool, now: u64) -> Result<(), Box<dyn Error>> {
    let mut volunteer = Volunteer::read(mine)?;
    let text = std::fs::read_to_string(list).map_err(|error| format!("{list}: {error}"))?;
    let group = Group::of(&text, &volunteer).map_err(|error| format!("{list}, {error}"))?;
    print(kept_by(&volunteer));
    for part in group.lost_parts() {
        print(format_args!("nobody has part {part} any more: look for an old disk"));
    }
    let mut is_asked = false;
    for RarePart { part, holders, asked } in group.rare_parts(now) {
        is_asked |= asked.contains(&volunteer.name);
        let turn = match asked.as_slice() {
            [] => "Nobody else is in the list: find somebody".to_owned(),
            asked => format!("This week, {} should take it", asked.join(" and ")),
        };
        print(format_args!("part {part}: kept by {holders}. {turn}"));
    }
    match volunteer.look(&group, has_room, now) {
        Advice::Take(part) => print(format_args!("take part {part}")),
        // Their disk is full, or the part that they took last must stay a month.
        Advice::NothingToChange if is_asked => print("you cannot now: others are asked next week"),
        Advice::NothingToChange => print("nothing to change for you"),
    }
    Ok(volunteer.write(mine)?)
}

/// `you keep part 4 of 12`.
fn kept_by(volunteer: &Volunteer) -> String {
    let parts: Vec<String> = volunteer.kept().iter().map(u16::to_string).collect();
    format!("you keep part {} of {}", parts.join(" and "), volunteer.share.class_count())
}

#[cfg(test)]
mod tests;
