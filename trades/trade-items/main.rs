//! trade-items: two players exchange what they have, in one step or not at all, and the exchanges of a cheat can be taken back.
//!
//! trade-items                                plays two players, a cut line, and everybody who would like two swords for one
//! trade-items new-player <world> <player> <gold>
//! trade-items new-item   <world> <number> <kind> <player>
//! trade-items offer      <world> <player> <number> <to whom> <gives> <wants>      `7:0` is item 7, `9:500` item 9 and 500 gold
//! trade-items accept     <world> <player> <from whom> <number>
//! trade-items take-back  <world> <minutes>
//! trade-items bags       <world>

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/clock.rs"]
mod clock;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;
#[path = "../../utxo-store/shared/things.rs"]
mod things;
mod world;

use clock::now_seconds;
use counted::counted;
use world::{Bag, Goods, Offer, Outcome, World};

/// How long an offer waits for its answer.
const OFFER_SECONDS: u64 = 120;
const USAGE: &str = "usage: trade-items
       trade-items new-player <world> <player> <gold>
       trade-items new-item   <world> <number> <kind> <player>
       trade-items offer      <world> <player> <number> <to whom> <gives> <wants>
       trade-items accept     <world> <player> <from whom> <number>
       trade-items take-back  <world> <minutes>
       trade-items bags       <world>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    let [verb, folder, ref rest @ ..] = words[..] else {
        return if words.is_empty() {
            Ok(demonstration::play()?.join("\n"))
        } else {
            Err(USAGE.into())
        };
    };
    if !["new-player", "new-item", "offer", "accept", "take-back", "bags"].contains(&verb) {
        return Err(USAGE.into());
    }
    // A world begins with its first player.
    let open = if verb == "new-player" { World::open } else { World::open_existing };
    let mut world = open(Path::new(folder)).map_err(|why| format!("{folder}: {why}"))?;
    let answer = match (verb, rest) {
        ("new-player", [player, gold]) => {
            let made = world.new_player(player, number(gold)?);
            made.map(|()| format!("{player} has {gold} gold"))
        }
        ("new-item", [item, kind, player]) => {
            let made = world.new_item(number(item)?, kind, player);
            made.map(|()| format!("{player} has {kind} {item}"))
        }
        ("offer", [player, place, to, gives, wants]) => {
            let goods = |text: &&str| {
                Goods::read(text).ok_or_else(|| {
                    format!(
                        "{text}: goods are written 7,12:500, or 7:0 for an item, or :500 for gold"
                    )
                })
            };
            let offer = Offer {
                from: (*player).to_owned(),
                number: number(place)?,
                to: (*to).to_owned(),
                gives: goods(gives)?,
                wants: goods(wants)?,
                until_seconds: now_seconds()? + OFFER_SECONDS,
            };
            world.offer(&offer, now_seconds()?).map(|outcome| match outcome {
                Outcome::Done => format!("offer {place} waits for {to}"),
                Outcome::DoneBefore => format!("offer {place} for {to} is there already"),
            })
        }
        ("accept", [player, from, place]) => {
            world.accept(player, from, number(place)?, now_seconds()?).map(told)
        }
        ("take-back", [minutes]) => {
            let since = now_seconds()?.saturating_sub(number(minutes)?.saturating_mul(60));
            let taken = world.take_back_since(since);
            taken.map(|count| {
                format!("{} taken back, the last one first", counted(count, "exchange"))
            })
        }
        ("bags", []) => world.bags().map(|bags| {
            let lines: Vec<String> =
                bags.iter().map(|(player, bag)| bag_in_words(player, bag)).collect();
            lines.join("\n")
        }),
        _ => return Err(USAGE.into()),
    };
    answer.map_err(|why| why.to_string().into())
}

fn number(text: &str) -> Result<u64, String> {
    text.parse().map_err(|_| format!("{text}: a whole number is expected"))
}

fn told(outcome: Outcome) -> String {
    match outcome {
        Outcome::Done => "done".to_owned(),
        Outcome::DoneBefore => "done already, nothing moved again".to_owned(),
    }
}

/// `ada: 620 gold, shield 9`.
fn bag_in_words(player: &str, bag: &Bag) -> String {
    let items = bag.items.iter().map(|(item, kind)| format!(", {kind} {item}"));
    format!("{player}: {} gold{}", bag.gold, items.collect::<String>())
}
