//! A telephone, four people, two years; then everything that somebody can try with the log in their hands.

use std::fs;
use std::path::Path;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_shrincs::SecretKey;

use crate::clock::seconds_of;
use crate::custody::{Act, Kind, Log, People, check};
use crate::journal::{DIGEST_CHARACTERS, FIRST_LINE, next_digest};
use crate::keys::{make_keys, read_secret_key, structure_of_keys};
use crate::stage::Stage;
use crate::told;

pub const PHONE: &str = "phone-17";
pub const MEMORY: &[u8] = include_bytes!("sample/phone-17.bin");

/// The laboratory: the folder of the public keys, and the secret key of each person.
pub struct Laboratory {
    pub stage: Stage,
    keys: Vec<(String, SecretKey)>,
}

impl Laboratory {
    pub fn open(names: &[&str]) -> Result<Self, String> {
        let stage = Stage::new("custody-log")?;
        fs::create_dir_all(stage.at("people")).map_err(|error| error.to_string())?;
        let mut keys = Vec::new();
        for name in names {
            let secret = stage.at(&format!("{name}.secret"));
            let public = stage.at(&format!("people/{name}.public"));
            make_keys(&secret, &public).map_err(|error| error.to_string())?;
            let structure = structure_of_keys().map_err(|error| error.to_string())?;
            keys.push(((*name).to_owned(), read_secret_key(&secret, structure)?));
        }
        Ok(Self { stage, keys })
    }

    pub fn people(&self) -> Result<People, String> {
        People::in_folder(&self.stage.at("people"))
    }

    pub fn key(&self, name: &str) -> Result<&SecretKey, String> {
        let found = self.keys.iter().find(|(person, _)| person == name);
        found.map(|(_, key)| key).ok_or_else(|| format!("{name} has no key"))
    }

    /// Adds an act to the log, signed by the two people that it names.
    pub fn add(&self, log: &str, act: Act) -> Result<[u8; 32], String> {
        let (holder, other) = (self.key(&act.holder)?, self.key(&act.other)?);
        Log::open(&self.stage.at(log), self.people()?)?.add(act, holder, other)
    }
}

pub fn act(
    kind: Kind,
    time: &str,
    [holder, other]: [&str; 2],
    content: Option<&[u8]>,
) -> Result<Act, String> {
    Ok(Act {
        kind,
        exhibit: PHONE.to_owned(),
        time_seconds: seconds_of(time)?,
        holder: holder.to_owned(),
        other: other.to_owned(),
        content: content.map(Sha256::digest),
    })
}

/// Four acts in two years. Gives the seal of the last one.
pub fn two_years(laboratory: &Laboratory, log: &str) -> Result<[u8; 32], String> {
    let acts = [
        act(Kind::Taken, "2027-03-02 09:14", ["ana", "ben"], Some(MEMORY))?,
        act(Kind::Handed, "2027-03-02 17:40", ["ana", "chloe"], None)?,
        act(Kind::Opened, "2027-04-11 10:02", ["chloe", "david"], Some(MEMORY))?,
        act(Kind::Handed, "2029-02-19 08:30", ["chloe", "david"], None)?,
    ];
    let mut seal = [0; 32];
    for act in acts {
        seal = laboratory.add(log, act)?;
    }
    Ok(seal)
}

/// The lines of a log, each with the digest that it should have: what somebody who knows the format writes.
pub fn with_new_digests(lines: &[String]) -> String {
    let mut digest = Sha256::digest(FIRST_LINE.as_bytes());
    let mut log = FIRST_LINE.to_owned();
    for line in lines {
        let rest = &line[DIGEST_CHARACTERS..];
        digest = next_digest(&digest, rest.as_bytes());
        log = format!("{log}{}{rest}\n", hex::encode(&digest));
    }
    log
}

pub fn lines_of(log: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(log).map_err(|error| error.to_string())?;
    Ok(text.lines().skip(1).map(str::to_owned).collect())
}

pub fn play() -> Result<Vec<String>, String> {
    let laboratory = Laboratory::open(&["ana", "ben", "chloe", "david"])?;
    let seal = two_years(&laboratory, "log")?;
    let log = laboratory.stage.at("log");
    let people = laboratory.people()?;
    let (custody, place) = check(&log, &people, &seal)?;
    let mut said = vec![told(&custody, place), String::new()];
    let mut show = |what: &str, outcome: String| said.push(format!("{what:<45}{outcome}"));
    let lines = lines_of(&log)?;
    let shown = |forged: &str| -> Result<String, String> {
        let path = laboratory.stage.put("forged", forged)?;
        let answer = check(&path, &people, &seal).map(|_| "NOBODY SEES IT".to_owned());
        Ok(answer.unwrap_or_else(|why| why.replace(&format!("{}: ", path.display()), "")))
    };

    let was_chloe: Vec<String> = lines.iter().map(|line| line.replace("chloe", "ben")).collect();
    show("somebody writes ben in place of chloe:", shown(&with_new_digests(&was_chloe))?);
    let without_the_opening = [&lines[..2], &lines[3..]].concat();
    show("they take the opening away:", shown(&with_new_digests(&without_the_opening))?);
    show("they cut the last act:", shown(&with_new_digests(&lines[..3]))?);

    let strangers = Laboratory::open(&["ana", "ben", "chloe", "david"])?;
    two_years(&strangers, "log")?;
    show("they write it all again with keys of theirs:", {
        shown(&fs::read_to_string(strangers.stage.at("log")).map_err(|error| error.to_string())?)?
    });

    let alone = act(Kind::Opened, "2029-02-20 11:00", ["david", "david"], Some(MEMORY))?;
    show("david opens it alone:", refusal(laboratory.add("log", alone)));
    let not_theirs = act(Kind::Handed, "2029-02-20 11:00", ["ana", "ben"], None)?;
    show("ana gives what she no longer has:", refusal(laboratory.add("log", not_theirs)));
    let last_year = act(Kind::Handed, "2028-02-20 11:00", ["david", "ben"], None)?;
    show("david dates an act of last year:", refusal(laboratory.add("log", last_year)));
    Ok(said)
}

fn refusal(added: Result<[u8; 32], String>) -> String {
    added.map_or_else(|why| why, |_| "IT IS WRITTEN".to_owned())
}
