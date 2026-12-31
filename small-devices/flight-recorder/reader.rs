//! On your computer, afterwards: the log, from a copy of the chip and the pairing key of the machine.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};

use bitcoin2050_zstd::{DecoderLimits, decompress};

use crate::device::{
    GOES_ON, HEADER_BYTES, LENGTH_BYTES, LINK_BYTES, SECTOR_BYTES, STARTED_AGAIN, WORN_OUT,
    piece_length, sector_number,
};
use crate::sealed::{Archive, Saved};

/// The four bytes that start every zstd frame, and that are not on the chip.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const LARGEST_PIECE_BYTES: u64 = 1 << 16;
/// An erased flash holds ones.
const NOTHING: u8 = 0xFF;

const NOT_OPENED: &str = "a piece that was cut, or worn out, or that this key did not write";
const ERASED: &str = "nothing is there any more: somebody erased it, or it is worn out";
const PASSED: &str = "worn out: the recorder went past it";
/// In the log, where a line was cut: the rest of it is not on the chip.
pub const CUT: &str = "[…]";
pub const STARTS_AGAIN: &str =
    "the recorder starts again here, and what it had not written yet is lost";

/// What a chip holds.
#[derive(Debug, Default)]
pub struct Recording {
    /// The log. Nothing is put together over a hole: a line between brackets says that there is one.
    pub text: Vec<u8>,
    pub sectors: usize,
    /// Where the log is not whole, in its order.
    pub holes: Vec<Hole>,
    /// The sectors that are worn out, that were erased, or that have a piece cut by the end of the power, worn out, or that this key does not open.
    pub damaged: Vec<(usize, &'static str)>,
}

/// A place in the log where something is missing.
#[derive(Debug, PartialEq, Eq)]
pub struct Hole {
    /// The line of the text that says it, from 1.
    pub line: usize,
    pub reason: String,
}

struct Piece {
    /// The number of the piece before it, or its own when there was none.
    before: u32,
    /// What happened between the two.
    since: u32,
    text: Vec<u8>,
    /// The sector where it was.
    place: usize,
}

/// Reads a copy of the whole chip. `first` is what the pairing key starts with.
pub fn read(chip: &[u8], first: Saved) -> Recording {
    let chip = read_once(chip);
    let mut archive = Archive::new(first);
    let mut recording = Recording::default();
    // The chip is a ring. Each piece has the number of its seal, that nobody can change: they say where the log starts.
    let mut pieces = BTreeMap::new();
    let (mut worn, mut empty, mut newest) = (Vec::new(), BTreeSet::new(), None);
    for (place, sector) in chip.chunks(SECTOR_BYTES).enumerate() {
        let Some((header, content)) = sector.split_first_chunk::<HEADER_BYTES>() else {
            continue;
        };
        if *header == WORN_OUT {
            worn.push((place, PASSED));
            continue;
        }
        let Some(number) = sector_number(*header) else {
            empty.insert(place);
            continue;
        };
        newest = newest.max(Some(number));
        let (found, is_whole) = pieces_of(content, place, &mut archive);
        recording.sectors += usize::from(!found.is_empty());
        if !is_whole {
            recording.damaged.push((place, NOT_OPENED));
        }
        pieces.extend(found);
    }
    let passed = recording.join(&pieces, chip.len() / SECTOR_BYTES);
    // The sectors are started in turn: none before the newest one is empty, but those that the recorder went past.
    if let Some(newest) = newest {
        let erased = empty.difference(&passed).filter(|place| **place <= newest as usize);
        recording.damaged.extend(erased.map(|place| (*place, ERASED)));
        recording.damaged.extend(worn);
        recording.damaged.sort_unstable();
    }
    recording
}

/// A chip that is read as a larger one begins again at its end, and gives the same bytes twice, or four times.
fn read_once(copy: &[u8]) -> &[u8] {
    let (first, second) = copy.split_at(copy.len() / 2);
    if copy.len() > SECTOR_BYTES && first == second { read_once(first) } else { copy }
}

/// The pieces of a sector, by the number of their seal, and whether that is all that is written there. Where a piece does not open, the next one
/// may start at any byte: its seal says when it is one.
fn pieces_of(content: &[u8], place: usize, archive: &mut Archive) -> (Vec<(u32, Piece)>, bool) {
    let (mut found, mut is_whole) = (Vec::new(), true);
    let mut left = content;
    while let Some((first, after)) = left.split_first() {
        if let Some((number, piece, rest)) = open(archive, left, place) {
            found.push((number, piece));
            left = rest;
        } else {
            is_whole &= *first == NOTHING;
            left = after;
        }
    }
    (found, is_whole)
}

/// The piece that starts here: its number, what it holds, and what comes after it.
fn open<'chip>(
    archive: &mut Archive,
    start: &'chip [u8],
    place: usize,
) -> Option<(u32, Piece, &'chip [u8])> {
    let (length, after) = start.split_first_chunk::<LENGTH_BYTES>()?;
    let (sealed, rest) = after.split_at_checked(piece_length(*length)?)?;
    let (number, content) = archive.open(sealed).ok()?;
    let (link, packed) = content.split_first_chunk::<LINK_BYTES>()?;
    let (numbers, _) = link.as_chunks();
    let [before, since] = [numbers[0], numbers[1]].map(u32::from_be_bytes);
    let limits = DecoderLimits::for_output(LARGEST_PIECE_BYTES);
    let text = decompress(&[&MAGIC, packed].concat(), &limits, None).ok()?;
    Some((number, Piece { before, since, text, place }, rest))
}

impl Recording {
    /// Puts the pieces one after the other, and says where one is missing. Gives the sectors that the recorder went past: the piece before them and
    /// the one behind them follow each other.
    fn join(&mut self, pieces: &BTreeMap<u32, Piece>, sectors: usize) -> BTreeSet<usize> {
        let mut passed = BTreeSet::new();
        let mut last: Option<(u32, &Piece)> = None;
        for (number, piece) in pieces {
            let follows = last.is_some_and(|(last, _)| last == piece.before);
            if let Some((_, last)) = last {
                if follows {
                    passed.extend(between(last.place, piece.place, sectors));
                } else {
                    self.end_the_line();
                    self.tell(missing_between(last.place, piece.place));
                }
                self.tell_what_happened(piece.since);
            }
            if !follows && piece.since == GOES_ON {
                self.text.extend(CUT.as_bytes());
            }
            self.text.extend(&piece.text);
            last = Some((*number, piece));
        }
        self.end_the_line();
        passed
    }

    fn tell_what_happened(&mut self, since: u32) {
        let reason = match since {
            GOES_ON => return,
            STARTED_AGAIN => STARTS_AGAIN.to_owned(),
            lost => format!("{lost} bytes of the log are lost here: the chip refused them"),
        };
        self.end_the_line();
        self.tell(reason);
    }

    fn end_the_line(&mut self) {
        if self.text.last().is_some_and(|last| *last != b'\n') {
            self.text.extend(CUT.as_bytes());
            self.text.push(b'\n');
        }
    }

    fn tell(&mut self, reason: String) {
        let line = self.text.split(|byte| *byte == b'\n').count();
        self.text.extend(format!("[{reason}]\n").as_bytes());
        self.holes.push(Hole { line, reason });
    }
}

/// The sectors after `last` and before `next`, on a chip that is a ring.
fn between(last: usize, next: usize, sectors: usize) -> impl Iterator<Item = usize> {
    let steps = (next + sectors - last) % sectors;
    (1..steps).map(move |step| (last + step) % sectors)
}

fn missing_between(last: usize, next: usize) -> String {
    if last == next {
        return format!("a part of the log is missing here, in sector {last}");
    }
    format!("a part of the log is missing here, between sector {last} and sector {next}")
}
