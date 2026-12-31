//! Ana, Ben and Eve share the key of a club on this computer, and somebody tries to sign for them.

use std::error::Error;
use std::fs;
use std::path::Path;

use crate::attacker::Attack;
use crate::board::{PUBLIC_KEY, deal};
use crate::files::named;
use crate::keys::read_public_key;
use crate::order::{Order, PURPOSE};
use crate::paper::PART_GIVEN;
use crate::signing::{check, text_to_sign};
use crate::town::{Town, all_at_once};

const TEXT: &str = "pay 1,200 euros to the plumber";

pub fn run() -> Result<String, Box<dyn Error>> {
    let mut town = Town::new(&["ana", "ben", "eve"])?;
    deal(&town.members()?, 2, &town.folder.join("dealt"))?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<26}{outcome}"));

    show("Ana and Eve sign:", &signed(&town, ["ana", "eve"], "first"));
    town.take_new_ports()?;
    show("Ben and Eve sign:", &signed(&town, ["ben", "eve"], "second"));

    town.take_new_ports()?;
    let listener = town.stand_on_the_way("eve", "ana", Attack::Listen)?;
    let outcome = signed(&town, ["ana", "eve"], "listened");
    let loot = listener.join().map_err(|_| "the attacker has stopped")?;
    let was_read = loot.bytes.windows(7).any(|bytes| bytes == b"plumber");
    let read = if was_read { "the text" } else { "nothing" };
    show("somebody listens:", &format!("{outcome}, and they read {read}"));

    town.take_new_ports()?;
    town.cut_the_last_word(("eve", "ana"), 2, PART_GIVEN, true)?;
    town.patience = Town::LONG;
    let outcome = signed(&town, ["ana", "eve"], "cut");
    let is_back = town.take_told().iter().any(|line| line.contains("Waiting for them to be back"));
    let when = if is_back { ", once the line is back" } else { "" };
    show("they cut the last word:", &format!("{outcome}{when}"));
    town.patience = Town::SHORT;

    town.take_new_ports()?;
    town.stand_on_the_way("eve", "ana", Attack::Between)?;
    let answers = all_at_once(&["ana", "eve"], |name| {
        let other = if name == "ana" { "eve" } else { "ana" };
        signed_by(&town, name, other, "between", TEXT)
    });
    show("they stand in the middle:", &format!("Eve learns: {}", answers[1]));

    town.take_new_ports()?;
    let stranger = town.stranger_calls("ana", PURPOSE)?;
    let outcome = signed(&town, ["ana", "eve"], "stranger");
    let answered = stranger.join().map_err(|_| "the stranger has stopped")?;
    let is_out = answered.starts_with("the other end does not let us in");
    let answered = if is_out { "not let in" } else { &answered };
    show("they call with their key:", &format!("{answered}, and {outcome}"));

    town.take_new_ports()?;
    let share = town.folder.join("dealt/ben");
    fs::remove_dir_all(&share).map_err(|error| named(&share, &error))?;
    copy_folder(&town.folder.join("dealt/eve"), &share)?;
    let answers = all_at_once(&["ben", "eve"], |name| {
        let other = if name == "ben" { "eve" } else { "ben" };
        signed_by(&town, name, other, "same-share", TEXT)
    });
    show("one share, twice:", &answers[0]);
    Ok(lines.join("\n"))
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
}

/// What the two of them get in the end.
fn signed(town: &Town, pair: [&str; 2], result: &str) -> String {
    let answers = all_at_once(&pair, |name| {
        let other = if name == pair[0] { pair[1] } else { pair[0] };
        signed_by(town, name, other, result, TEXT)
    });
    if answers.iter().all(|answer| answer == "a good signature") {
        "a good signature".to_owned()
    } else {
        format!("no signature. {}", answers.join("; "))
    }
}

fn signed_by(town: &Town, name: &str, other: &str, result: &str, text: &str) -> String {
    let (secret, people) = (town.secret(name), town.people(name));
    let share = town.folder.join("dealt").join(name);
    let signature = town.folder.join(format!("{result}-{name}"));
    let (share, signature) = (share.as_path(), signature.as_path());
    let order =
        Order { secret: &secret, people: &people, share, text, signature, with: vec![other] };
    let signed = order.sign(town.patience, &|line| town.tell(line)).and_then(|_| {
        check(&read_public_key(&share.join(PUBLIC_KEY))?, &text_to_sign(text), signature)?;
        Ok("a good signature".to_owned())
    });
    signed.unwrap_or_else(|error| error.to_string())
}
