//! Ana and Ben sign a contract on this computer, and somebody on the way tries everything.

use std::error::Error;
use std::path::Path;

use crate::attacker::Attack;
use crate::contract::{PURPOSE, sign};
use crate::files::with_ending;
use crate::keys::read_public_key;
use crate::paper::PART_GIVEN;
use crate::signing::{check, text_to_sign};
use crate::town::{Town, all_at_once};

const TEXT: &str = "Ana sells the boat to Ben for 9,000 euros";
const BOTH: [&str; 2] = ["ana", "ben"];

pub fn run() -> Result<String, Box<dyn Error>> {
    let mut town = Town::new(&BOTH)?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<26}{outcome}"));

    show("Ana and Ben sign:", &signed(&town, "first", TEXT));

    town.take_new_ports()?;
    let listener = town.stand_on_the_way("ben", "ana", Attack::Listen)?;
    let outcome = signed(&town, "listened", TEXT);
    let loot = listener.join().map_err(|_| "the attacker has stopped")?;
    let was_read = loot.bytes.windows(8).any(|bytes| bytes == b"the boat");
    let read = if was_read { "the contract" } else { "nothing" };
    show("somebody listens:", &format!("{outcome}, and they read {read}"));

    town.take_new_ports()?;
    let again = town.say_again("ana", loot.said);
    let ana_alone = all_at_once(&["ana"], |name| signed_by(&town, name, "again", TEXT));
    again.join().map_err(|_| "the attacker has stopped")?;
    show("they say it all again:", &format!("nobody comes in. Ana learns: {}", ana_alone[0]));

    town.take_new_ports()?;
    town.stand_on_the_way("ben", "ana", Attack::Change)?;
    show("they change one bit:", &signed(&town, "changed", TEXT));

    town.take_new_ports()?;
    town.cut_the_last_word(("ben", "ana"), 2, PART_GIVEN, true)?;
    town.patience = Town::LONG;
    let outcome = signed(&town, "cut", TEXT);
    let is_back = town.take_told().iter().any(|line| line.contains("Waiting for them to be back"));
    let when = if is_back { ", once the line is back" } else { "" };
    show("they cut the last word:", &format!("{outcome}{when}"));
    town.patience = Town::SHORT;

    town.take_new_ports()?;
    town.cut_the_last_word(("ben", "ana"), 2, PART_GIVEN, false)?;
    let answers = all_at_once(&BOTH, |name| signed_by(&town, name, "never-back", TEXT));
    show("it never comes back:", &format!("Ana has {}. Ben learns: {}", answers[0], answers[1]));

    town.take_new_ports()?;
    town.stand_on_the_way("ben", "ana", Attack::Between)?;
    let answers = all_at_once(&BOTH, |name| signed_by(&town, name, "between", TEXT));
    show("they stand in the middle:", &format!("Ben learns: {}", answers[1]));

    town.take_new_ports()?;
    let stranger = town.stranger_calls("ana", PURPOSE)?;
    let outcome = signed(&town, "stranger", TEXT);
    let answered = stranger.join().map_err(|_| "the stranger has stopped")?;
    let answered = if answered.starts_with("the other end does not let us in") {
        "not let in"
    } else {
        &answered
    };
    show("they call with their key:", &format!("{answered}, and {outcome}"));

    town.take_new_ports()?;
    let texts = ["9,000", "900"].map(|price| TEXT.replace("9,000", price));
    let answers = all_at_once(&BOTH, |name| {
        signed_by(&town, name, "other-text", &texts[usize::from(name == "ben")])
    });
    show("Ben reads another price:", &answers[0]);
    Ok(lines.join("\n"))
}

/// What the two of them get in the end.
fn signed(town: &Town, result: &str, text: &str) -> String {
    let answers = all_at_once(&BOTH, |name| signed_by(town, name, result, text));
    if answers.iter().all(|answer| answer == "a good signature") {
        "a good signature".to_owned()
    } else {
        format!("no signature. Ana learns: {}. Ben learns: {}", answers[0], answers[1])
    }
}

fn signed_by(town: &Town, name: &str, result: &str, text: &str) -> String {
    let result = town.folder.join(format!("{result}-{name}"));
    let told = |line: &str| town.tell(line);
    let people = town.people(name);
    match sign(&town.secret(name), &people, text, &result, town.patience, &told) {
        Ok(_) => verified(&result, text).unwrap_or_else(|error| error.to_string()),
        Err(error) => error.to_string(),
    }
}

fn verified(result: &Path, text: &str) -> Result<String, Box<dyn Error>> {
    let joint_key = read_public_key(&with_ending(result, ".public"))?;
    check(&joint_key, &text_to_sign(text), &with_ending(result, ".signature"))?;
    Ok("a good signature".to_owned())
}
