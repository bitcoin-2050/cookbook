//! Which treatment each patient of a trial receives: drawn so that nobody chose it, that nobody who recruits can guess the next one, and that
//! anybody can check at the end.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::Path;

use bitcoin2050_primitives::BlockHash;

use crate::counted::counted;
use crate::hidden_draw::{Announcement, HiddenDraw, Secret};
use crate::new_file::{NewFile, wait_for, with_ending};
use crate::plan_lines::PlanLines;

const WORDS: [&str; 6] = ["trial", "network", "block", "arm", "hospital", "places"];
/// In a run of places, each arm comes this many times, the one or the other by chance. With one size, whoever counts would know the last ones.
const TIMES_IN_A_RUN: [usize; 2] = [2, 3];
const MOST_PLACES: usize = 100_000;
/// Before the fingerprint that was announced and the hash of the block, on the first line of the register.
const START: &str = "announced ";
const TITLES: &str = "hospital,place,patient,arm,seal";

/// What is announced before the block: whoever could change a word of it later would choose who receives what.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub name: String,
    pub network: String,
    /// The height of the block that nobody has seen yet.
    pub block: usize,
    /// What a patient may receive. Two of them, or more.
    pub arms: Vec<String>,
    pub hospitals: Vec<String>,
    /// In each hospital, at most.
    pub places: usize,
}

impl Plan {
    /// One thing a line, its word first: `trial`, `network`, `block`, `places` once each, and a line for each `arm` and each `hospital`.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut lines = PlanLines::read(text, &WORDS)?;
        let (name, network) = (lines.once("trial")?, lines.once("network")?);
        let (block, places) = (lines.number("block")?, lines.number("places")?);
        let (arms, hospitals) = (lines.all("arm"), lines.all("hospital"));
        if let Some(name) = arms.iter().chain(&hospitals).find(|name| name.contains(',')) {
            return Err(format!("`{name}`: an arm or a hospital has no comma"));
        }
        if arms.len() < 2 || hospitals.is_empty() {
            return Err("a trial has two arms or more, and a hospital or more".to_owned());
        }
        if !(1..=MOST_PLACES).contains(&places) {
            return Err(format!("places: from 1 to {MOST_PLACES} in each hospital"));
        }
        Ok(Self { name, network, block, arms, hospitals, places })
    }

    pub fn announcement(&self, secret: &Secret) -> Announcement {
        Announcement::new(&self.network, self.block, &self.to_string(), secret)
    }
}

/// What has the fingerprint: the same text, whatever your editor puts at the end of the lines.
impl fmt::Display for Plan {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { name, network, block, arms, hospitals, places } = self;
        write!(formatter, "trial {name}\nnetwork {network}\nblock {block}\n")?;
        arms.iter().try_for_each(|arm| writeln!(formatter, "arm {arm}"))?;
        hospitals.iter().try_for_each(|hospital| writeln!(formatter, "hospital {hospital}"))?;
        writeln!(formatter, "places {places}")
    }
}

/// The arm of each place of a hospital, in the order in which patients come. All along it, the arms stay as many, within three patients.
pub fn arms_of<'plan>(plan: &'plan Plan, draw: &HiddenDraw, hospital: &str) -> Vec<&'plan str> {
    let mut numbers = draw.numbers(&format!("hospital {hospital}"));
    let mut arms = Vec::with_capacity(plan.places);
    while arms.len() < plan.places {
        let times = TIMES_IN_A_RUN[usize::from(numbers.below(2) == 1)];
        let every_arm = plan.arms.iter().map(String::as_str);
        let mut run: Vec<&str> = every_arm.cycle().take(times * plan.arms.len()).collect();
        numbers.shuffle(&mut run);
        arms.extend(run);
    }
    arms.truncate(plan.places);
    arms
}

/// A patient who has a place, and the arm that goes with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub hospital: String,
    /// 1 for the first patient of the hospital.
    pub place: usize,
    pub patient: String,
    pub arm: String,
    /// It stands for this line and for all those before it.
    pub seal: String,
}

/// Who came, in the order in which they came. It is checked whole each time that it is read.
pub struct Register<'plan> {
    plan: &'plan Plan,
    announced: String,
    pub block: BlockHash,
    draw: HiddenDraw,
    arms: BTreeMap<&'plan str, Vec<&'plan str>>,
    pub entries: Vec<Entry>,
}

impl<'plan> Register<'plan> {
    /// Starts a trial: `announced` is the fingerprint that everybody saw, and `block` the hash of the block, once it is there for good.
    pub fn start(
        plan: &'plan Plan,
        secret: &Secret,
        announced: &str,
        block: BlockHash,
    ) -> Result<Self, String> {
        let announcement = plan.announcement(secret);
        announcement.check(announced)?;
        let draw = HiddenDraw::open(&announcement, secret, &block);
        let arms = plan.hospitals.iter().map(|hospital| {
            let hospital = hospital.as_str();
            (hospital, arms_of(plan, &draw, hospital))
        });
        let (arms, announced) = (arms.collect(), announcement.fingerprint());
        Ok(Self { plan, announced, block, draw, arms, entries: Vec::new() })
    }

    /// Believes a line only when the draw gives the same one.
    pub fn read(plan: &'plan Plan, secret: &Secret, text: &str) -> Result<Self, String> {
        let mut lines = (1..).zip(text.lines());
        let mut head = || lines.next().map_or("", |(_, line)| line);
        let start = head().strip_prefix(START).and_then(|start| start.split_once(", block "));
        let start = start.and_then(|(announced, block)| Some((announced, block.parse().ok()?)));
        let (announced, block) = start.ok_or("line 1: this is no register of a trial")?;
        if head() != TITLES {
            return Err(format!("line 2: `{TITLES}` is expected"));
        }
        let mut register = Self::start(plan, secret, announced, block)?;
        for (number, line) in lines {
            let at_line = |why: String| format!("line {number}: {why}");
            let cells: Vec<&str> = line.split(',').collect();
            let [hospital, place, patient, arm, seal] = cells[..] else {
                return Err(at_line(format!(
                    "{}, and 5 are expected",
                    counted(cells.len(), "cell")
                )));
            };
            let drawn = register.add(hospital, patient).map_err(at_line)?.clone();
            if drawn.place.to_string() != place {
                return Err(at_line(format!(
                    "this is the place {} of {hospital}, and the register says {place}",
                    drawn.place
                )));
            }
            if drawn.arm != arm {
                return Err(at_line(format!(
                    "{patient}: the draw gives {}, and the register says {arm}",
                    drawn.arm
                )));
            }
            if drawn.seal != seal {
                return Err(at_line(format!("{patient}: a line was changed, moved or taken out")));
            }
        }
        Ok(register)
    }

    /// Gives a patient the next place of the hospital. Nobody can skip one: the next patient always has the next place.
    pub fn add(&mut self, hospital: &str, patient: &str) -> Result<&Entry, String> {
        let (hospital, arms) = self
            .arms
            .get_key_value(hospital)
            .ok_or_else(|| format!("{hospital}: this hospital is not in the plan"))?;
        if patient.is_empty() || patient.contains([',', '\n', '\r']) {
            return Err(format!("{patient:?}: a patient has a code, without a comma"));
        }
        if let Some(known) = self.entries.iter().find(|entry| entry.patient == patient) {
            let Entry { hospital, place, arm, .. } = known;
            return Err(format!("{patient} has the place {place} of {hospital} already: {arm}"));
        }
        let taken = self.entries.iter().filter(|entry| entry.hospital == *hospital).count();
        let arm = arms.get(taken).ok_or_else(|| match self.plan.places {
            1 => format!("{hospital}: the only place of the plan is taken"),
            places => format!("{hospital}: the {places} places of the plan are taken"),
        })?;
        let place = taken + 1;
        let before = self.entries.last().map_or("", |entry| &entry.seal);
        let seal = self.draw.seal(&format!("{before}\n{hospital},{place},{patient},{arm}"));
        let [hospital, patient, arm] = [hospital, patient, arm].map(str::to_owned);
        self.entries.push(Entry { hospital, place, patient, arm, seal });
        self.entries.last().ok_or_else(|| "the line that was just added is gone".to_owned())
    }

    /// How many lines this seal answers for: it is that of the last of them.
    pub fn lines_under(&self, seal: &str) -> Option<usize> {
        let last = self.entries.iter().position(|entry| entry.seal.eq_ignore_ascii_case(seal))?;
        Some(last + 1)
    }

    /// The list of a hospital, those who are still to come included: for whoever has the secret alone.
    pub fn arms_of_hospital(&self, hospital: &str) -> &[&'plan str] {
        self.arms.get(hospital).map_or(&[], Vec::as_slice)
    }

    /// How many patients each arm of each hospital has.
    pub fn counts(&self) -> BTreeMap<(&str, &str), usize> {
        let mut counts = BTreeMap::new();
        for hospital in &self.plan.hospitals {
            for arm in &self.plan.arms {
                counts.insert((hospital.as_str(), arm.as_str()), 0);
            }
        }
        for entry in &self.entries {
            *counts.entry((&entry.hospital, &entry.arm)).or_default() += 1;
        }
        counts
    }
}

impl fmt::Display for Register<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "{START}{}, block {}\n{TITLES}", self.announced, self.block)?;
        self.entries.iter().try_for_each(|entry| {
            let Entry { hospital, place, patient, arm, seal } = entry;
            writeln!(formatter, "{hospital},{place},{patient},{arm},{seal}")
        })
    }
}

/// Gives the next place to a patient, in the file of the register. You know the arm once it is on the disk: whatever happens next, this patient
/// has this place. Two people who ask at the same moment have two places.
pub fn give_next_place(
    file: &Path,
    plan: &Plan,
    secret: &Secret,
    hospital: &str,
    patient: &str,
) -> Result<Entry, String> {
    let _alone = wait_for(&with_ending(file, ".lock")).map_err(|error| error.to_string())?;
    let mut register = read_register(file, plan, secret)?;
    let entry = register.add(hospital, patient)?.clone();
    let written = NewFile::in_place_of(file).and_then(|mut new| {
        new.write_all(register.to_string().as_bytes())?;
        new.replace()
    });
    written.map_err(|error| error.to_string())?;
    Ok(entry)
}

/// A register that is not there is no empty one: somebody has lost it, or taken it away.
pub fn read_register<'plan>(
    file: &Path,
    plan: &'plan Plan,
    secret: &Secret,
) -> Result<Register<'plan>, String> {
    let text = fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))?;
    Register::read(plan, secret, &text).map_err(|why| format!("{}, {why}", file.display()))
}
