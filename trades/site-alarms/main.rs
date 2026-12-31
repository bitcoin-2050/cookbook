//! site-alarms: three hundred antennas, a line that falls, and a centre that must know what happened first.
//!
//! site-alarms                             plays a storm over three antennas, and somebody on the line
//! site-alarms new-keys <name>             once for the centre, once for each site
//! site-alarms raise  <memory> <minor, major or critical> <text>           on the site, with or without a line
//! site-alarms call   <memory> <address> <site.secret> <centre.public>     on the site, each minute
//! site-alarms serve  <address> <centre.secret> <folder of the sites> <journals>
//! site-alarms order  <journals> <site> <what to do>
//! site-alarms list   <journals>           every alarm, in the order in which they happened

use std::error::Error;
use std::ffi::OsString;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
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
#[cfg(all(test, unix))]
#[path = "../shared/little_room.rs"]
mod little_room;
#[path = "../shared/office.rs"]
mod office;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
#[path = "../shared/outbox.rs"]
mod outbox;
#[cfg(test)]
#[path = "../shared/outbox_tests.rs"]
mod outbox_tests;
mod site;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/turn.rs"]
mod turn;
#[path = "../shared/whole_lines.rs"]
mod whole_lines;

use centre::{Alarm, Centre, PURPOSE, Severity};
use clock::written_to_the_second;
use counted::counted;
use site::{Site, Told};

const USAGE: &str = "usage: site-alarms
       site-alarms new-keys <name>
       site-alarms raise  <memory> <minor, major or critical> <text>
       site-alarms call   <memory> <address> <site.secret> <centre.public>
       site-alarms serve  <address> <centre.secret> <folder of the sites> <journals>
       site-alarms order  <journals> <site> <what to do>
       site-alarms list   <journals>";

fn main() -> ExitCode {
    command::answer(run)
}

/// Opens the memory of a box, and shows the half of a line that was behind it: an alarm may have been in it.
fn open(memory: &str) -> Result<Site, String> {
    let site = Site::open(Path::new(memory))?;
    if !site.half_line().is_empty() {
        let half_line = site.half_line();
        command::tell(format_args!("the last line has no end, and is not counted: {half_line:?}"));
    }
    Ok(site)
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
        ["raise", memory, severity, text] => {
            let severity = Severity::of(severity).ok_or(USAGE)?;
            let number = open(memory)?.raise(now_ms()?, severity, text)?;
            Ok(format!("alarm {number} waits for the line"))
        }
        ["call", memory, address, secret, centre] => {
            let site = open(memory)?;
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let line = caller.call(address, &read_person(centre)?);
            let waiting = counted(site.waiting()? as u64, "alarm");
            let line = line.map_err(|error| format!("{error}. Kept here: {waiting}"))?;
            Ok(told(&site.report(line, now_ms()?, |_| ())?))
        }
        ["serve", address, secret, sites, journals] => {
            serve_sites(address, secret, sites, journals)
        }
        ["order", journals, site, order] => {
            let centre = Centre::open(Path::new(journals))?;
            let number = centre.order(site, order)?;
            let is_new = if centre.has_heard(site) {
                String::new()
            } else {
                format!(
                    " for the first time: its key is {site}.public, or this name has a wrong letter"
                )
            };
            Ok(format!("order {number} waits for {site} to call{is_new}"))
        }
        ["list", journals] => {
            let centre = Centre::open(Path::new(journals))?;
            for (site, order) in centre.waiting_orders()? {
                let (number, order) = (order.number, order.text);
                command::tell(format_args!("order {number} still waits for {site}: {order}"));
            }
            let (alarms, unread) = centre.in_order()?;
            let lines: Vec<String> = alarms.iter().map(in_words).chain(unread.clone()).collect();
            if unread.is_empty() { Ok(lines.join("\n")) } else { Err(lines.join("\n").into()) }
        }
        _ => Err(USAGE.into()),
    }
}

fn now_ms() -> Result<u64, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_err(|_| "the clock of this computer is not set".to_owned())?;
    u64::try_from(now.as_millis()).map_err(|error| error.to_string())
}

fn serve_sites(
    address: &str,
    secret: &str,
    sites: &str,
    journals: &str,
) -> Result<String, Box<dyn Error>> {
    let centre = Centre::open(Path::new(journals))?;
    let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(sites)?)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::note(format_args!("the centre waits for its sites on {address}"));
    serve(&listener, &Arc::new(door), move |caller, site| {
        let heard = site.map_err(|error| error.to_string()).and_then(|mut site| {
            let heard = centre.answer(&mut site, now_ms()?)?;
            Ok(format!("{}: {}", site.person().name, counted(heard.alarms, "new alarm")))
        });
        let line = heard.unwrap_or_else(|why| format!("{caller}: {why}"));
        writeln!(io::stdout(), "{line}").ok(); // nobody may be there to read it
    })?;
    Ok("no call comes any more".to_owned())
}

fn told(told: &Told) -> String {
    let mut lines = vec![format!("{} told", counted(told.alarms, "alarm"))];
    lines.extend(told.obeyed.iter().map(|order| format!("obeyed: {order}")));
    lines.extend(told.refused.iter().map(|order| format!("too old, refused: {order}")));
    lines.join("\n")
}

/// `2027-08-14 03:12:07.250  mill-hill  critical  the power is out`.
fn in_words((site, alarm): &(String, Alarm)) -> String {
    let (seconds, thousandths) = (alarm.time_ms / 1_000, alarm.time_ms % 1_000);
    let when = written_to_the_second(seconds);
    format!("{when}.{thousandths:03}  {site}  {}  {}", alarm.severity, alarm.text)
}
