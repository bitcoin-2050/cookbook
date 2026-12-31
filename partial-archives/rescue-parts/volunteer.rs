//! One of those who keep an archive together: which parts they have, and which one they should take when too few have it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::Path;

use bitcoin2050_partial_archives::{
    ArchiveClasses, ChoiceRules, ClassHolders, ExtraClass, ExtraDecision, Situation,
    decide_extra_class,
};
use bitcoin2050_primitives::Sha256;
use unicode_normalization::UnicodeNormalization;

use crate::shares::read_share;
use crate::whole_file::write_whole;

pub const SECONDS_PER_WEEK: u64 = 7 * 24 * 3600;

/// What this volunteer keeps, and the number that makes them choose otherwise than the others.
#[derive(Debug, PartialEq)]
pub struct Volunteer {
    pub name: String,
    pub share: ArchiveClasses,
    drawn: u64,
    /// A part taken because too few had it.
    pub extra: Option<ExtraClass>,
    /// The one that they were told to take, until they say that they have it.
    pub to_take: Option<u16>,
}

/// What to do now.
#[derive(Debug, PartialEq, Eq)]
pub enum Advice {
    NothingToChange,
    Take(u16),
}

impl Volunteer {
    /// `parts` is a number of parts, one of which is drawn, or a share that you chose, as `12:4`.
    pub fn draw(name: &str, parts: &str) -> Result<Self, Box<dyn Error>> {
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(format!("{name:?}: a name is one word, the one of the list").into());
        }
        let drawn = u64::from_le_bytes(random()?);
        let share = if parts.contains(':') {
            read_share(parts)?
        } else {
            let count: u16 = parts.parse().map_err(|_| format!("how many parts is {parts}?"))?;
            let part = u64::from_le_bytes(random()?).checked_rem(count.into());
            ArchiveClasses::parse(&format!("{count}:{}", part.unwrap_or_default()))?
        };
        Ok(Self { name: one_name(name), share, drawn, extra: None, to_take: None })
    }

    /// Looks at who has what. The advice is the same until it is followed, or until enough of the others did it.
    pub fn look(&mut self, group: &Group, has_room: bool, now: u64) -> Advice {
        let rare = group.rare_parts(now);
        self.to_take = self.to_take.filter(|part| rare.iter().any(|rare| rare.part == *part));
        if self.to_take.is_none() {
            // The parts that nobody has any more, and those that it is the turn of others to take, are passed over.
            let for_me = rare.iter().filter(|rare| rare.asked.contains(&self.name));
            let for_me: BTreeSet<u16> = for_me.map(|rare| rare.part).collect();
            let passed_over = (0..group.part_count).filter(|part| !for_me.contains(part)).collect();
            let situation = Situation {
                holders: &group.holders_besides(&self.name),
                own_classes: self.share.kept(),
                not_found: &passed_over,
                extra: self.extra,
                has_room_for_extra: has_room,
                now_unix_seconds: now,
                drawn: self.drawn,
            };
            self.to_take = match decide_extra_class(&situation, &ChoiceRules::default()) {
                ExtraDecision::Keep => None,
                ExtraDecision::Adopt { class } | ExtraDecision::Switch { taken: class, .. } => {
                    Some(class)
                }
            };
        }
        self.to_take.map_or(Advice::NothingToChange, Advice::Take)
    }

    /// The part is here, and whole. Gives the one that may go now, if they had taken one before.
    pub fn have(&mut self, part: u16, now: u64) -> Result<Option<u16>, String> {
        if self.to_take != Some(part) {
            return Err(format!("nobody asked you to take the part {part}"));
        }
        self.to_take = None;
        let before = self.extra.replace(ExtraClass { class: part, since_unix_seconds: now });
        Ok(before.map(|before| before.class))
    }

    /// The parts on their disk.
    pub fn kept(&self) -> BTreeSet<u16> {
        self.share.kept().iter().copied().chain(self.extra.map(|extra| extra.class)).collect()
    }

    pub fn read(file: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()));
        Self::from_text(&text?).map_err(|error| format!("{}: {error}", file.display()))
    }

    pub fn write(&self, file: &Path) -> Result<(), String> {
        write_whole(file, self.to_text().as_bytes())
    }

    pub fn to_text(&self) -> String {
        let extra = self.extra.map_or_else(String::new, |extra| {
            format!("extra {} {}\n", extra.class, extra.since_unix_seconds)
        });
        let to_take = self.to_take.map_or_else(String::new, |part| format!("to-take {part}\n"));
        let Self { name, share, drawn, .. } = self;
        format!("name {name}\nshare {share}\ndrawn {drawn}\n{extra}{to_take}")
    }

    pub fn from_text(text: &str) -> Result<Self, Box<dyn Error>> {
        let (mut name, mut share, mut drawn) = (None, None, None);
        let (mut extra, mut to_take) = (None, None);
        for line in text.lines() {
            match line.split(' ').collect::<Vec<_>>().as_slice() {
                ["name", text] => name = Some(one_name(text)),
                ["share", text] => share = Some(ArchiveClasses::parse(text)?),
                ["drawn", number] => drawn = Some(number.parse()?),
                ["extra", class, since] => {
                    let since_unix_seconds = since.parse()?;
                    extra = Some(ExtraClass { class: class.parse()?, since_unix_seconds });
                }
                ["to-take", part] => to_take = Some(part.parse()?),
                _ => return Err(format!("this program did not write this: {line}").into()),
            }
        }
        let name = name.ok_or("the name is missing")?;
        let share = share.ok_or("the share is missing")?;
        let drawn = drawn.ok_or("the number drawn is missing")?;
        Ok(Self { name, share, drawn, extra, to_take })
    }
}

/// Everybody who keeps the archive, you included, and what each has.
pub struct Group {
    part_count: u16,
    kept: BTreeMap<String, BTreeSet<u16>>,
}

/// A part that too few have, and those who are asked to take it this week: as many as it takes, and no more.
#[derive(Debug, PartialEq, Eq)]
pub struct RarePart {
    pub part: u16,
    pub holders: usize,
    pub asked: Vec<String>,
}

impl Group {
    /// On each line of the list, a volunteer and what they showed that they have: `alice 12:0,5`. Your own line may be there or not: what
    /// counts for you is what you have now.
    pub fn of(list: &str, you: &Volunteer) -> Result<Self, String> {
        let mut kept = BTreeMap::new();
        let list = list.trim_start_matches('\u{feff}'); // Notepad puts it before the first name
        for (number, line) in (1..).zip(list.lines()) {
            let at_line = |reason: &dyn std::fmt::Display| format!("line {number}: {reason}");
            let (name, share) =
                line.split_once(' ').ok_or_else(|| at_line(&"what do they have?"))?;
            let name = one_name(name);
            let share = read_share(share).map_err(|error| at_line(&error))?;
            if share.class_count() != you.share.class_count() {
                return Err(at_line(&"the parts are not cut as yours"));
            }
            // Counted as two, they would be a copy that does not exist.
            if kept.insert(name.clone(), share.kept().clone()).is_some() {
                return Err(at_line(&format!("{name} is there twice")));
            }
        }
        kept.insert(you.name.clone(), you.kept());
        Ok(Self { part_count: you.share.class_count().get(), kept })
    }

    /// Those that nobody has: no volunteer can give them any more.
    pub fn lost_parts(&self) -> Vec<u16> {
        (0..self.part_count).filter(|part| self.holder_count(*part) == 0).collect()
    }

    /// Everybody who reads the same list in the same week finds the same names. Whoever is asked may be away: the next week, it is the turn
    /// of others.
    pub fn rare_parts(&self, now: u64) -> Vec<RarePart> {
        let enough = usize::try_from(ChoiceRules::default().at_risk_holders).unwrap_or(usize::MAX);
        let mut rare = Vec::new();
        for part in 0..self.part_count {
            let holders = self.holder_count(part);
            if !(1..enough).contains(&holders) {
                continue;
            }
            let others = self.kept.iter().filter(|(_, kept)| !kept.contains(&part));
            let mut asked: Vec<String> = others.map(|(name, _)| name.clone()).collect();
            let week = now / SECONDS_PER_WEEK;
            let turn = |name: &String| Sha256::digest(format!("{week} {part} {name}").as_bytes());
            asked.sort_by_cached_key(turn);
            asked.truncate(enough - holders);
            rare.push(RarePart { part, holders, asked });
        }
        rare
    }

    fn holder_count(&self, part: u16) -> usize {
        self.kept.values().filter(|kept| kept.contains(&part)).count()
    }

    fn holders_besides(&self, name: &str) -> ClassHolders {
        let others = self.kept.iter().filter(|(other, _)| other.as_str() != name);
        ClassHolders::counted(self.part_count, others.map(|(_, kept)| kept))
    }
}

/// `Jose\u{301}` and `josé` are one person, whatever the capitals and the keyboard: each program must find the same names, and count each person
/// once.
fn one_name(name: &str) -> String {
    name.to_lowercase().nfc().collect()
}

fn random() -> Result<[u8; 8], getrandom::Error> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}
