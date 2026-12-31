//! On board: what goes down during the next pass, the most useful first, and what the ground has already.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::key_files::KeptLine;
use crate::list::List;
use crate::new_file::NewFile;
use crate::order::{Group, Thing, best_order, those_that_fit};
use crate::sealed::{Direction, Kept, Opener, Refusal, Sealer, number_of};
use crate::segments::{FRAMES_PER_KEY, Runs, Segment, Tag, parts_in, read_answer};

/// What is on board, a line for each file: `file,worth,bytes,needs`.
const LIST: &str = "list.csv";
/// What the ground said of each file: the parts that it lacks.
const SAID: &str = "said-by-the-ground";

/// What the ground still lacks, for each file that it spoke of. Nothing: it has the whole file.
type Said = BTreeMap<Tag, Runs>;

pub struct Satellite {
    folder: PathBuf,
    sealer: Sealer<KeptLine>,
    opener: Opener,
    /// Where the present key of what the ground says is kept.
    kept: KeptLine,
    said: Said,
    /// What went wrong on board, to be told with the next pass: nothing there stops the radio.
    troubles: Vec<String>,
}

/// What goes down during a pass.
#[derive(Debug, Default)]
pub struct Pass {
    pub frames: Vec<Vec<u8>>,
    /// The name of each file, and how many of its frames are there.
    pub files: Vec<(String, usize)>,
    /// How many files wait for another pass, those that go down in part included.
    pub waiting: usize,
    /// Why a file of the list was left out, a line for each. The others go down.
    pub troubles: Vec<String>,
}

/// A file that the ground does not have yet.
struct Candidate {
    name: String,
    segment: Segment,
    missing: Vec<u16>,
}

impl Candidate {
    fn frames(&self) -> i64 {
        i64::try_from(self.missing.len()).unwrap_or(i64::MAX)
    }
}

impl Satellite {
    /// `key_file` is the key of this satellite, and `folder` holds the list and its files.
    pub fn open(key_file: &Path, folder: &Path) -> Result<Self, Box<dyn Error>> {
        let (line, kept) = KeptLine::beside(key_file, Direction::FromDevice, FRAMES_PER_KEY)?;
        let sealer = Sealer::new(line, kept);
        let (line, kept) = KeptLine::beside(key_file, Direction::ToDevice, FRAMES_PER_KEY)?;
        // Without it, the satellite sends again what the ground has: that costs room, and a satellite that is silent costs the mission.
        let (said, troubles) = match read_said(&folder.join(SAID)) {
            Ok(said) => (said, Vec::new()),
            Err(trouble) => (Said::new(), vec![trouble]),
        };
        // The ground is a computer, whose files may be put back as they were: its messages have a salt.
        let opener = Opener::new(line).salted();
        Ok(Self { folder: folder.to_owned(), sealer, opener, kept, said, troubles })
    }

    /// The frames of a pass that carries `room` of them. A file comes after those that it needs, or once the ground has them; what is cut by the end
    /// of the pass goes on during the next one.
    pub fn pass(&mut self, room: usize) -> Result<Pass, Box<dyn Error>> {
        let (list, wrong_lines) = List::read_unwatched(&self.folder.join(LIST))?;
        self.troubles.extend(wrong_lines);
        let known = self.said.len();
        let (candidates, mut things) = self.candidates(&list);
        if self.said.len() < known {
            let written = write_said(&self.folder.join(SAID), &self.said);
            self.troubles.extend(written.err().map(|error| error.to_string()));
        }
        let groups = self.order_of(&candidates, &mut things)?;
        let mut pass = Pass { waiting: candidates.len(), ..Pass::default() };
        for (place, frames) in shares(&things, &groups, room)? {
            let Candidate { name, segment, missing } = &candidates[place];
            for part in &missing[..frames] {
                pass.frames.push(self.sealer.seal(&segment.frame(*part))?);
            }
            pass.waiting -= usize::from(frames == missing.len());
            pass.files.push((name.clone(), frames));
        }
        pass.troubles = std::mem::take(&mut self.troubles);
        Ok(pass)
    }

    /// The files that the ground lacks, and for each its worth, its frames, and those that it needs among them.
    fn candidates(&mut self, list: &List) -> (Vec<Candidate>, Vec<Thing>) {
        let mut candidates = Vec::new();
        let mut place_of = BTreeMap::new();
        let mut on_board = BTreeSet::new();
        for (place, name) in list.names.iter().enumerate() {
            let bytes = fs::read(self.folder.join(name));
            let segment = bytes
                .map_err(|error| format!("{name}: {error}"))
                .and_then(|bytes| Segment::pack(name, &bytes));
            let segment = match segment {
                Ok(segment) => segment,
                Err(trouble) => {
                    self.troubles.push(trouble);
                    continue;
                }
            };
            on_board.insert(segment.tag);
            let missing: Vec<u16> = match self.said.get(&segment.tag) {
                Some(runs) => parts_in(runs).filter(|part| *part < segment.parts()).collect(),
                None => (0..segment.parts()).collect(),
            };
            if !missing.is_empty() {
                place_of.insert(place, candidates.len());
                candidates.push(Candidate { name: name.clone(), segment, missing });
            }
        }
        let things = place_of.iter().map(|(place, candidate)| {
            let Thing { brings, needs, .. } = &list.things[*place];
            Thing {
                brings: *brings,
                takes: candidates[*candidate].frames(),
                // What the ground has already is no longer waited for.
                needs: needs.iter().filter_map(|need| place_of.get(need).copied()).collect(),
            }
        });
        let things = things.collect();
        // What the ground said of a file that is gone, or of its version of before, serves nobody.
        self.said.retain(|tag, _| on_board.contains(tag));
        (candidates, things)
    }

    /// The files, the most useful first. When the list has two that wait for one another, no file waits for another one, and this is told.
    fn order_of(
        &mut self,
        candidates: &[Candidate],
        things: &mut [Thing],
    ) -> Result<Vec<Group>, Box<dyn Error>> {
        best_order(things).or_else(|error| {
            let trouble = error.in_words(|place| candidates[place].name.clone());
            self.troubles.push(format!("{LIST}: {trouble}: each file goes down alone"));
            for thing in &mut *things {
                thing.needs.clear();
            }
            Ok(best_order(things)?)
        })
    }

    /// Takes what the ground says after a pass. Only the ground can say it, and each answer counts once: somebody who says "I have it all" in its place would
    /// make the satellite forget its photos.
    pub fn hear(&mut self, answer: &[u8]) -> Result<(), Box<dyn Error>> {
        // Somebody may hold an answer back, and let it go after a newer one: it says what was true yesterday.
        if number_of(answer)? < self.opener.next_number() {
            return Err(Refusal::TooLate.into());
        }
        let lacks = read_answer(&self.opener.open(answer)?).ok_or(Refusal::Unwanted)?;
        self.said.extend(lacks.into_iter().map(|lack| (lack.tag, lack.missing)));
        // In this order: cut between the two, the same answer is taken again, and says the same.
        write_said(&self.folder.join(SAID), &self.said)?;
        Ok(self.kept.write(self.opener.saved())?)
    }
}

/// The places of the files that go down, each with how many of its frames: the best choice of whole files, then the start of the next one.
fn shares(
    things: &[Thing],
    groups: &[Group],
    room: usize,
) -> Result<Vec<(usize, usize)>, Box<dyn Error>> {
    let room = i64::try_from(room)?;
    let whole = those_that_fit(things, groups, room);
    let mut left = room - whole.iter().map(|place| things[*place].takes).sum::<i64>();
    let is_in: BTreeSet<usize> = whole.iter().copied().collect();
    let mut shares = Vec::new();
    for place in &whole {
        shares.push((*place, usize::try_from(things[*place].takes)?));
    }
    let mut others = groups.iter().flat_map(|group| &group.members).filter(|place| {
        let Thing { brings, needs, .. } = &things[**place];
        !is_in.contains(place) && *brings > 0 && needs.iter().all(|need| is_in.contains(need))
    });
    while let Some(place) = others.next().filter(|_| left > 0) {
        let frames = left.min(things[*place].takes);
        shares.push((*place, usize::try_from(frames)?));
        left -= frames;
    }
    Ok(shares)
}

/// `0f3c5a7e9b1d 3-7 12-12`, a line for each file. No run: the ground has it.
fn read_said(file: &Path) -> Result<Said, String> {
    let text = match fs::read_to_string(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Said::new()),
        text => text.map_err(|error| format!("{}: {error}", file.display()))?,
    };
    let read = |line: &str| {
        let mut words = line.split(' ');
        let tag = Tag::from_digits(words.next()?)?;
        let run = |word: &str| {
            let (first, last) = word.split_once('-')?;
            Some((first.parse().ok()?, last.parse().ok()?))
        };
        Some((tag, words.map(run).collect::<Option<Runs>>()?))
    };
    let said = text.lines().map(read).collect::<Option<Said>>();
    said.ok_or_else(|| format!("{}: it was changed", file.display()))
}

fn write_said(file: &Path, said: &Said) -> std::io::Result<()> {
    let line = |(tag, runs): (&Tag, &Runs)| {
        let runs = runs.iter().map(|(first, last)| format!(" {first}-{last}"));
        tag.digits() + &runs.collect::<String>() + "\n"
    };
    let mut new = NewFile::in_place_of(file)?;
    new.write_all(said.iter().map(line).collect::<String>().as_bytes())?;
    new.replace()
}
