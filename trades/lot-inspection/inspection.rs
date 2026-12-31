//! Which meters of a delivery to inspect, and what the answer says of each lot: drawn so that nobody chose, and that nobody knows before the
//! inspector is at the door.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

use bitcoin2050_primitives::BlockHash;

use crate::hidden_draw::{Announcement, HiddenDraw, Secret};
use crate::plan_lines::{PlanLines, whole_number};

const WORDS: [&str; 4] = ["inspection", "network", "block", "lots"];
/// In the folder that everybody has: how the inspection is done, and what was delivered.
const PLAN_FILE: &str = "plan.txt";
const METERS_FILE: &str = "meters.csv";
const METERS_TITLES: &str = "meter,lot";
pub const RESULTS_TITLES: &str = "lot,meter,result";
const GOOD: &str = "good";
const BAD: &str = "bad";

/// For lots up to this size: how many meters are taken, and how many of them may be bad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub up_to: usize,
    pub take: usize,
    pub allow: usize,
}

impl Sample {
    /// `up to 150, take 20, allow 1`.
    fn read(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split(',').map(str::trim).collect();
        let number = |place: usize, word: &str| {
            let part = parts.get(place).and_then(|part| part.strip_prefix(word));
            whole_number(part.ok_or_else(|| {
                format!("lots {text}: `lots up to 150, take 20, allow 1` is expected")
            })?)
        };
        let (up_to, take, allow) =
            (number(0, "up to ")?, number(1, "take ")?, number(2, "allow ")?);
        if allow >= take {
            return Err(format!("lots {text}: this refuses no lot, whatever is found"));
        }
        Ok(Self { up_to, take, allow })
    }
}

/// All that is announced before the block, with the fingerprint of a secret: whoever could change a word of it later would choose the meters.
#[derive(Debug, PartialEq, Eq)]
pub struct Inspection {
    pub name: String,
    pub network: String,
    /// The height of the block that nobody has seen yet.
    pub block: usize,
    /// From the smallest lots to the largest.
    samples: Vec<Sample>,
    /// The meters of each lot. The order of your table does not count.
    lots: BTreeMap<String, BTreeSet<String>>,
}

impl Inspection {
    /// Reads the plan and the table of the meters in this folder.
    pub fn read_folder(folder: &Path) -> Result<Self, String> {
        let read = |name: &str| {
            let file = folder.join(name);
            fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))
        };
        let (plan, meters) = (read(PLAN_FILE)?, read(METERS_FILE)?);
        Self::read(&plan, &meters).map_err(|why| format!("{}: {why}", folder.display()))
    }

    pub fn read(plan: &str, meters: &str) -> Result<Self, String> {
        let in_plan = |why: String| format!("{PLAN_FILE}: {why}");
        let mut lines = PlanLines::read(plan, &WORDS).map_err(in_plan)?;
        let samples = lines.all("lots");
        let samples = samples.iter().map(|text| Sample::read(text)).collect::<Result<Vec<_>, _>>();
        let samples = samples.map_err(in_plan)?;
        if samples.is_empty() || !samples.is_sorted_by(|one, next| one.up_to < next.up_to) {
            return Err(in_plan("the lines `lots` go from the smallest to the largest".to_owned()));
        }
        let inspection = Self {
            name: lines.once("inspection").map_err(in_plan)?,
            network: lines.once("network").map_err(in_plan)?,
            block: lines.number("block").map_err(in_plan)?,
            samples,
            lots: lots_of(meters).map_err(|why| format!("{METERS_FILE}, {why}"))?,
        };
        for (lot, meters) in &inspection.lots {
            inspection.sample_of(meters.len()).ok_or_else(|| {
                let word = if meters.len() == 1 { "meter" } else { "meters" };
                in_plan(format!("no line `lots` is for the {} {word} of {lot}", meters.len()))
            })?;
        }
        Ok(inspection)
    }

    pub fn announcement(&self, secret: &Secret) -> Announcement {
        Announcement::new(&self.network, self.block, &self.to_string(), secret)
    }

    /// The meters to inspect in each lot. `announced` is the fingerprint that everybody saw, and `block` the hash of the block, once it is there for
    /// good.
    pub fn draw(
        &self,
        secret: &Secret,
        announced: &str,
        block: &BlockHash,
    ) -> Result<Sampled<'_>, String> {
        let announcement = self.announcement(secret);
        announcement.check(announced)?;
        let draw = HiddenDraw::open(&announcement, secret, block);
        let drawn = self.lots.iter().map(|(lot, meters)| {
            let sample =
                self.sample_of(meters.len()).ok_or("this lot is too large for the plan")?;
            let mut all: Vec<&str> = meters.iter().map(String::as_str).collect();
            draw.numbers(&format!("lot {lot}")).shuffle(&mut all);
            let taken = all.into_iter().take(sample.take).collect();
            Ok((lot.as_str(), Drawn { taken, out_of: meters.len(), allow: sample.allow }))
        });
        drawn.collect()
    }

    fn sample_of(&self, lot_size: usize) -> Option<Sample> {
        self.samples.iter().copied().find(|sample| lot_size <= sample.up_to)
    }
}

/// What has the fingerprint.
impl fmt::Display for Inspection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { name, network, block, samples, lots } = self;
        writeln!(formatter, "inspection {name}\nnetwork {network}\nblock {block}")?;
        for Sample { up_to, take, allow } in samples {
            writeln!(formatter, "lots up to {up_to}, take {take}, allow {allow}")?;
        }
        for (lot, meters) in lots {
            meters.iter().try_for_each(|meter| writeln!(formatter, "{meter},{lot}"))?;
        }
        Ok(())
    }
}

fn lots_of(text: &str) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut lots: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut lot_of: BTreeMap<&str, &str> = BTreeMap::new();
    for (number, [meter, lot]) in rows(text, METERS_TITLES)? {
        if let Some(known) = lot_of.insert(meter, lot) {
            return Err(format!("line {number}: {meter} is there already, in the lot {known}"));
        }
        lots.entry(lot.to_owned()).or_default().insert(meter.to_owned());
    }
    if lots.is_empty() {
        return Err("line 2: there is no meter".to_owned());
    }
    Ok(lots)
}

/// The rows of a table that a spreadsheet saved as CSV, each with the number of its line. No cell is empty: a result that is missing is told.
fn rows<'text, const CELLS: usize>(
    text: &'text str,
    titles: &str,
) -> Result<Vec<(usize, [&'text str; CELLS])>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = (1..).zip(text.lines().map(str::trim)).filter(|(_, line)| !line.is_empty());
    if lines.next().is_none_or(|(_, first)| first != titles) {
        return Err(format!("line 1: `{titles}` is expected"));
    }
    let read = |(number, line): (usize, &'text str)| {
        let cells: Vec<&str> = line.split(',').map(str::trim).collect();
        let cells = <[&str; CELLS]>::try_from(cells).ok();
        let cells = cells.filter(|cells| cells.iter().all(|cell| !cell.is_empty()));
        Ok((
            number,
            cells.ok_or_else(|| {
                format!("line {number}: `{titles}` is expected, and no cell is empty")
            })?,
        ))
    };
    lines.map(read).collect()
}

/// The meters of a lot that were drawn.
#[derive(Debug, PartialEq, Eq)]
pub struct Drawn<'lot> {
    pub taken: BTreeSet<&'lot str>,
    pub out_of: usize,
    /// How many may be bad.
    pub allow: usize,
}

/// By the name of the lot.
pub type Sampled<'lot> = BTreeMap<&'lot str, Drawn<'lot>>;

/// What the inspector found in a lot.
#[derive(Debug, PartialEq, Eq)]
pub struct Verdict<'lot> {
    pub lot: &'lot str,
    pub inspected: usize,
    pub out_of: usize,
    pub bad: usize,
    pub allow: usize,
}

impl Verdict<'_> {
    pub fn is_accepted(&self) -> bool {
        self.bad <= self.allow
    }
}

/// The answer for each lot, from a table that has `good` or `bad` for each meter that was drawn. One that was not drawn counts for nothing: it may
/// be there in the place of a bad one. And one that is missing gives no answer: it may be bad.
pub fn judge<'lot>(drawn: &Sampled<'lot>, results: &str) -> Result<Vec<Verdict<'lot>>, String> {
    let mut is_bad: BTreeMap<(&str, &str), bool> = BTreeMap::new();
    for (number, [lot, meter, result]) in rows(results, RESULTS_TITLES)? {
        let is_drawn = drawn.get(lot).is_some_and(|drawn| drawn.taken.contains(meter));
        if !is_drawn {
            return Err(format!("line {number}: {meter} of {lot} was not drawn"));
        }
        let found = match result {
            GOOD => false,
            BAD => true,
            other => return Err(format!("line {number}: `{other}`: it is {GOOD} or {BAD}")),
        };
        if is_bad.insert((lot, meter), found).is_some() {
            return Err(format!("line {number}: {meter} has a result already"));
        }
    }
    let verdict = |(&lot, drawn): (&&'lot str, &Drawn)| {
        let mut bad = 0;
        for meter in &drawn.taken {
            let found = is_bad.get(&(lot, *meter));
            let is_bad =
                found.ok_or_else(|| format!("{meter} of {lot} was drawn, and has no result"))?;
            bad += usize::from(*is_bad);
        }
        let Drawn { taken, out_of, allow } = drawn;
        Ok(Verdict { lot, inspected: taken.len(), out_of: *out_of, bad, allow: *allow })
    };
    drawn.iter().map(verdict).collect()
}
