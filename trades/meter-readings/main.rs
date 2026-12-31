//! meter-readings: every index of ten thousand meters, each kept once, and a day that is closed when both ends have the same.
//!
//! meter-readings                       plays two posts, a line that is cut, and those who would rather pay less
//! meter-readings new-keys <name>       once for the centre, once for each post
//! meter-readings serve <address> <centre.secret> <folder of the posts> <folder of the readings>
//! meter-readings send  <address> <post.secret> <centre.public> <readings.csv>     every quarter of an hour, or when the line is back
//! meter-readings close <address> <post.secret> <centre.public> <readings.csv>     in the evening, with the whole day
//! meter-readings table <folder of the readings>                                   at the centre, while it does not serve

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bitcoin2050_private_line::{
    CallError, Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
mod centre;
#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../swiftsync/shared/lists.rs"]
mod lists;
#[path = "../shared/office.rs"]
mod office;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
mod post;
mod readings;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../../utxo-store/shared/things.rs"]
mod things;
#[path = "../shared/whole_lines.rs"]
mod whole_lines;

use centre::{Centre, DayOfPost, Kept, PURPOSE, answer_a_post};
use clock::{now_seconds, written_day};
use counted::counted;
use post::{Evening, Line};
use readings::Reading;

const SECONDS_IN_A_DAY: u64 = 86_400;
/// How many times a post calls again when its line is cut, with the same readings.
const MOST_CALLS: u32 = 5;
const TIME_BETWEEN_CALLS: Duration = Duration::from_secs(1);
const USAGE: &str = "usage: meter-readings
       meter-readings new-keys <name>
       meter-readings serve <address> <centre.secret> <folder of the posts> <folder of the readings>
       meter-readings send  <address> <post.secret> <centre.public> <readings.csv>
       meter-readings close <address> <post.secret> <centre.public> <readings.csv>
       meter-readings table <folder of the readings>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            let mark = fingerprint(&person.key);
            Ok(format!("{name}.secret: keep it here\n{name}.public: for the other end, {mark}"))
        }
        ["serve", address, secret, posts, folder] => serve_posts(address, secret, posts, folder),
        ["send", address, secret, centre, table] => {
            let readings = read_table(table)?;
            let kept = call((address, secret, centre), |line| line.send(&readings))?;
            told(kept.contradicted.is_empty(), in_words(&kept))
        }
        ["close", address, secret, centre, table] => {
            let readings = read_table(table)?;
            let days = call((address, secret, centre), |line| line.close(&readings))?;
            let lines = days.iter().map(|(day, evening)| {
                format!("{}: {}", written_day(day_seconds(*day)), evening_in_words(evening))
            });
            let is_closed =
                |(_, evening): &(u32, Evening)| matches!(evening, Evening::Closed { .. });
            told(days.iter().all(is_closed), lines.collect::<Vec<_>>().join("\n"))
        }
        ["table", folder] => {
            let table = Centre::open_existing(Path::new(folder))?.table()?;
            let line = |((day, post), of_post): (&(u32, String), &DayOfPost)| {
                format!("{}  {post}  {}", written_day(day_seconds(*day)), day_in_words(of_post))
            };
            Ok(table.iter().map(line).collect::<Vec<_>>().join("\n"))
        }
        _ => Err(USAGE.into()),
    }
}

fn told(is_right: bool, text: String) -> Result<String, Box<dyn Error>> {
    if is_right { Ok(text) } else { Err(text.into()) }
}

fn read_table(path: &str) -> Result<Vec<Reading>, String> {
    let table = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    Reading::read_all(&table).map_err(|why| format!("{path}, {why}"))
}

fn serve_posts(
    address: &str,
    secret: &str,
    posts: &str,
    folder: &str,
) -> Result<String, Box<dyn Error>> {
    fs::create_dir_all(folder).map_err(|error| format!("{folder}: {error}"))?;
    let centre = Mutex::new(Centre::open(Path::new(folder))?);
    let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(posts)?)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::note(format_args!("the centre waits for its posts on {address}"));
    serve(&listener, &Arc::new(door), move |caller, post| {
        let answered = post.and_then(|mut post| {
            let name = post.person().name.clone();
            answer_a_post(&centre, &mut post, now_seconds).map(|new| (name, new))
        });
        let line = match answered {
            Ok((name, new)) => format!("{name}: {}", counted(new, "new reading")),
            Err(error) => format!("{caller}: {error}"),
        };
        writeln!(io::stdout(), "{line}").ok(); // nobody may be there to read it
    })?;
    Ok("no call comes any more".to_owned())
}

/// Calls until the work is done. The same readings each time: however many calls it takes, each is kept once.
fn call<Done>(
    (address, secret, centre): (&str, &str, &str),
    mut work: impl FnMut(&mut Line) -> Result<Done, CallError>,
) -> Result<Done, Box<dyn Error>> {
    let (caller, centre) = (Caller::new(PURPOSE, OwnKey::from_file(secret)?), read_person(centre)?);
    let mut last = None;
    for number in 1..=MOST_CALLS {
        let done = caller.call(address, &centre).and_then(|call| {
            let mut line = Line::new(call)?;
            let done = work(&mut line)?;
            line.hang_up();
            Ok(done)
        });
        match done {
            Ok(done) => return Ok(done),
            Err(CallError::Declined(why)) => return Err(why.into()),
            Err(why) => {
                command::tell(format_args!("call {number} of {MOST_CALLS}: {why}"));
                last = Some(why);
            }
        }
        std::thread::sleep(TIME_BETWEEN_CALLS);
    }
    let why = last.map_or(String::new(), |why| why.to_string());
    Err(format!("nobody answers, send the same table again later: {why}").into())
}

fn day_seconds(day: u32) -> u64 {
    u64::from(day) * SECONDS_IN_A_DAY
}

fn in_words(kept: &Kept) -> String {
    let mut lines = vec![format!("{} new, {} known", kept.new, kept.known)];
    lines.extend(kept.contradicted.iter().map(ToString::to_string));
    lines.join("\n")
}

fn evening_in_words(evening: &Evening) -> String {
    match evening {
        Evening::Closed { readings, drawers_said_again } => {
            let same = format!("closed, both ends have the same {}", counted(*readings, "reading"));
            match drawers_said_again {
                0 => same,
                again => format!("{same}, after {again} of 256 drawers was said again"),
            }
        }
        Evening::Open { contradicted, only_at_the_centre } => {
            let mut lines = vec!["OPEN".to_owned()];
            lines.extend(contradicted.iter().map(|one| format!("  {one}")));
            if *only_at_the_centre > 0 {
                lines.push(format!(
                    "  only at the centre: {}",
                    counted(*only_at_the_centre, "reading")
                ));
            }
            lines.join("\n")
        }
    }
}

/// `24000 readings  250 meters  312.480 kWh  closed`.
fn day_in_words(day: &DayOfPost) -> String {
    let energy_wh = day.energy_wh();
    let state = if day.is_closed() { "closed" } else { "OPEN" };
    let went_back = day.that_went_back();
    let not_counted = if went_back.is_empty() {
        String::new()
    } else {
        let meters: Vec<String> = went_back.iter().map(u64::to_string).collect();
        format!("  NOT COUNTED, the index went back: meter {}", meters.join(", "))
    };
    format!(
        "{}  {}  {}.{:03} kWh  {state}{not_counted}",
        counted(day.readings, "reading"),
        counted(day.meters.len() as u64, "meter"),
        energy_wh / 1_000,
        energy_wh % 1_000
    )
}
