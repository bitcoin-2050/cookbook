//! Ana, Ben and Eve make a key on this computer, and somebody tries to have a share of it.

use std::error::Error;
use std::fs;

use crate::attacker::Attack;
use crate::board::{GROUP, Member, PUBLIC_KEY};
use crate::creation::{PURPOSE, SHARE_KEPT, make};
use crate::town::{Town, all_at_once};

const ALL: [&str; 3] = ["ana", "ben", "eve"];

pub fn run() -> Result<String, Box<dyn Error>> {
    let mut town = Town::new(&ALL)?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<26}{outcome}"));

    show("the three make a key:", &made(&town, "first"));

    town.take_new_ports()?;
    let listener = town.stand_on_the_way("eve", "ana", Attack::Listen)?;
    let outcome = made(&town, "listened");
    let loot = listener.join().map_err(|_| "the attacker has stopped")?;
    // What Ana and Eve said of their keys is no secret, and even that is not seen.
    let group = fs::read(town.folder.join("listened-ana").join(GROUP)).unwrap_or_default();
    let was_read = loot.bytes.windows(8).any(|bytes| group.windows(8).any(|key| key == bytes));
    let read = if was_read { "a key" } else { "nothing" };
    show("somebody listens:", &format!("{outcome}, and they read {read}"));

    town.take_new_ports()?;
    town.cut_the_last_word(("eve", "ana"), 3, SHARE_KEPT, true)?;
    town.patience = Town::LONG;
    let outcome = made(&town, "cut");
    let is_back = town.take_told().iter().any(|line| line.contains("Waiting for them to be back"));
    let when = if is_back { ", once the line is back" } else { "" };
    show("they cut the last word:", &format!("{outcome}{when}"));
    town.patience = Town::SHORT;

    town.take_new_ports()?;
    town.stand_on_the_way("eve", "ana", Attack::Between)?;
    let answers = all_at_once(&ALL, |name| made_by(&town, name, "between"));
    show("they stand in the middle:", &format!("Eve learns: {}", answers[2]));

    town.take_new_ports()?;
    let stranger = town.stranger_calls("ana", PURPOSE)?;
    let outcome = made(&town, "stranger");
    let answered = stranger.join().map_err(|_| "the stranger has stopped")?;
    let is_out = answered.starts_with("the other end does not let us in");
    let answered = if is_out { "not let in" } else { &answered };
    show("they call with their key:", &format!("{answered}, and {outcome}"));

    town.take_new_ports()?;
    let answers = all_at_once(&["ana", "eve"], |name| made_by(&town, name, "without-ben"));
    show("Ben does not come:", &format!("no key. Ana learns: {}", answers[0]));
    Ok(lines.join("\n"))
}

/// Whether the three have a share of one key.
fn made(town: &Town, result: &str) -> String {
    let answers = all_at_once(&ALL, |name| made_by(town, name, result));
    let keys = ALL
        .map(|name| fs::read(town.folder.join(format!("{result}-{name}")).join(PUBLIC_KEY)).ok());
    let is_one_key = keys[0].is_some() && keys.iter().all(|key| *key == keys[0]);
    if is_one_key && answers.iter().all(|answer| answer == "a share") {
        "a share for each, and one key".to_owned()
    } else {
        format!("no key. {}", answers.join("; "))
    }
}

fn made_by(town: &Town, name: &str, result: &str) -> String {
    let folder = town.folder.join(format!("{result}-{name}"));
    let told = |line: &str| town.tell(line);
    let (secret, people) = (town.secret(name), town.people(name));
    let made = make(&secret, &people, 2, &folder, town.patience, &told);
    // Read back: a share that does not go with the group is refused.
    let made = made.and_then(|_| Member::read(&folder));
    made.map_or_else(|error| error.to_string(), |_| "a share".to_owned())
}
