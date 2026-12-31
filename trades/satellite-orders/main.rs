//! satellite-orders: an order for a device that nobody will touch again, that two people must sign, and that is obeyed once.
//!
//! satellite-orders                               plays a satellite, a pass of its radio, and somebody with an antenna of their own
//! satellite-orders new-operator <operator>       a folder with a key: it stays with this person
//! satellite-orders team   <team.keys> <first> <second> <third>            the folders of the three operators
//! satellite-orders build  <device> <name> <team.keys>                     before it leaves
//! satellite-orders write  <order> <name> <number> <hours> <what to do>
//! satellite-orders sign   <order> <team.keys> <operator>
//! satellite-orders send   <order> <radio.key> <signal>                    what goes on the air
//! satellite-orders hear   <device> <signal>                               on board
//! satellite-orders change <order> <name> <number> <hours> <place of the operator> <new operator>      the order that changes a key

use std::error::Error;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use bitcoin2050_primitives::hex;
use bitcoin2050_shrincs::{FxmssStructure, KeyError, TreeShape};

#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
mod device;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/key_folder.rs"]
mod key_folder;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
mod order;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../shared/turn.rs"]
mod turn;
use counted::counted;

use clock::now_seconds;
use device::{Device, read_radio_key};
use files::{Readers, named, read_small, replace, write_new};
use key_folder::{KeyFolder, Kind, PUBLIC_KEY, counts_of_this_account};
use keys::read_public_key;
use order::{Order, Signed, Team, read_signed, seal};

/// 256 short signatures for each operator, the first ones of 548 bytes. Then long ones, for ever.
const TREE_DEPTH: u8 = 255;
const PATIENCE: Duration = Duration::from_secs(10);
const SECONDS_IN_AN_HOUR: u64 = 3_600;
const MOST_SIGNAL_BYTES: usize = 20_000;
const MOST_TEAM_BYTES: usize = 400;
const USAGE: &str = "usage: satellite-orders
       satellite-orders new-operator <operator>
       satellite-orders team   <team.keys> <first> <second> <third>
       satellite-orders build  <device> <name> <team.keys>
       satellite-orders write  <order> <name> <number> <hours> <what to do>
       satellite-orders sign   <order> <team.keys> <operator>
       satellite-orders send   <order> <radio.key> <signal>
       satellite-orders hear   <device> <signal>
       satellite-orders change <order> <name> <number> <hours> <place of the operator> <new operator>";

fn main() -> ExitCode {
    command::answer(|arguments| run(arguments, counts_of_this_account))
}

fn structure() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Unbalanced, TREE_DEPTH)
}

/// `counts` says where this account counts its signatures, and makes that place on Windows: only a key that is made or that signs asks for it.
fn run(
    arguments: &[OsString],
    counts: impl Fn() -> Result<PathBuf, String>,
) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-operator", operator] => {
            KeyFolder::create(Path::new(operator), &counts()?, structure()?)?;
            Ok(format!("{operator}: a key and the count of its signatures, never to copy"))
        }
        ["team", path, first, second, third] => {
            let mut lines = String::new();
            for operator in [first, second, third] {
                lines = lines + &hex::encode(&public_of(operator)?) + "\n";
            }
            team_of(&lines).ok_or("one of these keys is there twice")?;
            write_file(path, lines.as_bytes())?;
            Ok(format!("{path}: three operators, and {} of them must sign", order::NEEDED))
        }
        ["build", folder, name, team] => {
            Device::make(Path::new(folder), name, read_team(team)?)?;
            Ok(format!("{folder}: {name} is ready, and `{folder}/radio.key` is for the ground too"))
        }
        ["write", path, name, number, hours, text] => {
            write_order(path, name, number, hours, text.to_owned())
        }
        ["change", path, name, number, hours, place, operator] => {
            let place =
                place.parse().ok().filter(|place| *place < 3).ok_or("a place is 0, 1 or 2")?;
            write_order(path, name, number, hours, Order::new_key(place, &public_of(operator)?))
        }
        ["sign", path, team, operator] => {
            let mut signed = read_signed(Path::new(path))?;
            let mut key = KeyFolder::open(Path::new(operator), &counts()?, structure()?, PATIENCE)?;
            let (place, kind) = signed.sign(&read_team(team)?, &mut key, &public_of(operator)?)?;
            let written = replace(Path::new(path), Readers::Everybody, &signed.to_bytes());
            written.map_err(|error| named(Path::new(path), &error))?;
            let left = match kind {
                Kind::Short { left } => format!("{} left", counted(left, "short signature")),
                Kind::Long(why) => format!("a long signature: {why}"),
            };
            Ok(format!(
                "operator {place} signs order {}: {}; {left}",
                signed.order.number, signed.order.text
            ))
        }
        ["send", path, radio_key, signal] => {
            let signed = read_signed(Path::new(path))?;
            let sealed = seal(&signed.to_bytes(), &read_radio_key(Path::new(radio_key))?)?;
            write_file(signal, &sealed)?;
            Ok(format!("{signal}: {} bytes, {}", sealed.len(), on_the_air(sealed.len())))
        }
        ["hear", folder, signal] => {
            let mut device = Device::wake(Path::new(folder))?;
            let heard = read_small(Path::new(signal), MOST_SIGNAL_BYTES)?;
            let text = device.hear(&heard, now_seconds()?).map_err(|why| why.to_string())?;
            Ok(format!("{} does order {}: {text}", device.name, device.last_number))
        }
        _ => Err(USAGE.into()),
    }
}

fn write_order(
    path: &str,
    name: &str,
    number: &str,
    hours: &str,
    text: String,
) -> Result<String, Box<dyn Error>> {
    let number = number.parse().map_err(|_| format!("{number}: the number of an order"))?;
    let hours: u64 = hours.parse().map_err(|_| format!("{hours}: a number of hours"))?;
    // An order is written to the minute.
    let until_seconds = now_seconds()? / 60 * 60 + hours.saturating_mul(SECONDS_IN_AN_HOUR);
    let order = Order { device: name.to_owned(), number, until_seconds, text };
    write_file(path, &Signed::new(order)?.to_bytes())?;
    Ok(format!("{path}: order {number} for {name}, to sign by two operators"))
}

/// Ten bits on the air for each byte, as a radio modem sends them.
fn on_the_air(bytes: usize) -> String {
    let tenths = |bits_per_second: usize| {
        let tenths = (bytes * 100).div_ceil(bits_per_second);
        format!("{}.{} s at {bits_per_second} bauds", tenths / 10, tenths % 10)
    };
    format!("{}, {}", tenths(9_600), tenths(1_200))
}

fn public_of(operator: &str) -> Result<Vec<u8>, String> {
    Ok(read_public_key(&Path::new(operator).join(PUBLIC_KEY))?.to_vec())
}

fn read_team(path: &str) -> Result<Team, String> {
    let text = String::from_utf8(read_small(Path::new(path), MOST_TEAM_BYTES)?);
    let team = text.ok().and_then(|text| team_of(&text));
    team.ok_or_else(|| format!("{path}: a team is three different keys, a line of 96 digits each"))
}

/// Nothing when a key is there twice: one operator would be two.
fn team_of(text: &str) -> Option<Team> {
    let keys: Option<Vec<_>> =
        text.lines().map(|line| hex::decode(line).ok()?.try_into().ok()).collect();
    let team: Team = keys?.try_into().ok()?;
    let [first, second, third] = &team;
    (first != second && second != third && first != third).then_some(team)
}

fn write_file(path: &str, bytes: &[u8]) -> Result<(), String> {
    write_new(Path::new(path), Readers::OwnerOnly, |file| file.write_all(bytes))
}
