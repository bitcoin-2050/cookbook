//! Chooses what to put in an offline pack of a given size: the contents that people open the most, each with those that it needs.
//!
//! `offline-pack <contents.csv> <megabytes>`: under a line of titles, each line is `content,opened,kilobytes,needs`
//! `offline-pack <tasks.csv> 30 days`: with a unit, the room is counted as the third column is, in days here

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/list.rs"]
mod list;
#[path = "../shared/order.rs"]
mod order;
mod pack;
use counted::counted;

use list::List;
use pack::{Pack, pack};

const KILOBYTES_PER_MEGABYTE: i64 = 1_000;

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let (path, room, unit) = match arguments {
        [path, megabytes] => {
            let megabytes =
                whole_number(megabytes).ok_or("megabytes: a whole number is expected")?;
            (path, i64::from(megabytes) * KILOBYTES_PER_MEGABYTE, None)
        }
        [path, room, unit] => {
            let room = whole_number(room);
            let unit = unit.display().to_string();
            (path, room.ok_or(format!("{unit}: a whole number is expected"))?.into(), Some(unit))
        }
        _ => {
            return Err("usage: offline-pack <contents.csv> <megabytes>
       offline-pack <list.csv> <room> <unit>"
                .into());
        }
    };
    let list = List::read(Path::new(path))?;
    if list.things.is_empty() {
        return Err(format!("{}: there is no content", path.display()).into());
    }
    let pack = pack(&list.things, room).map_err(|error| list.in_words(&error))?;
    let in_all = list.things.iter().map(|content| content.brings).sum();
    // Not among the names, which another program may read.
    eprintln!("{}", summary(&pack, in_all, unit.as_deref()));
    if let Some(line) = doubt_about_the_unit(&list, room, unit.as_deref()) {
        eprintln!("{line}");
    }
    Ok(list.names_of(&pack.contents).join("\n"))
}

fn whole_number(word: &OsStr) -> Option<u32> {
    word.to_str()?.parse().ok()
}

/// Nobody asks for a pack of what they can take whole: it is a list in hours or in days, most often, and `24` was read as 24 megabytes.
fn doubt_about_the_unit(list: &List, room: i64, unit: Option<&str>) -> Option<String> {
    let all_takes: i64 = list.things.iter().map(|content| content.takes).sum();
    let megabytes = room / KILOBYTES_PER_MEGABYTE;
    (unit.is_none() && all_takes <= room).then(|| {
        format!(
            "the whole list fits: {megabytes} is in megabytes, {room} of what the third column counts. It counts hours? Write `{megabytes} hours`"
        )
    })
}

/// What the pack takes, and what it is worth out of `in_all`: in times that contents were opened, or in the words of a list of anything else.
fn summary(pack: &Pack, in_all: i64, unit: Option<&str>) -> String {
    let Pack { brings, takes, most_that_one_brings: most, .. } = *pack;
    let is_the_best = most == brings;
    match unit {
        None if is_the_best => format!(
            "{takes} kB, opened {} out of {in_all}: no pack of this size is opened more",
            counted(brings, "time")
        ),
        None => format!(
            "{takes} kB, opened {} out of {in_all}: no pack of this size is opened more than {}",
            counted(brings, "time"),
            counted(most, "time")
        ),
        Some(unit) if is_the_best => format!(
            "{takes} {unit}, worth {brings} out of {in_all}: nothing else that fits is worth more"
        ),
        Some(unit) => format!(
            "{takes} {unit}, worth {brings} out of {in_all}: nothing else that fits is worth more than {most}"
        ),
    }
}

#[cfg(test)]
mod tests;
