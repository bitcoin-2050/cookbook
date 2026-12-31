//! What the satellite and the ground both know: how a file is cut in frames that may be lost one by one, and how the ground says which ones it lacks.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::sealed::{ADDED_BYTES, SALT_BYTES};

/// What the radio carries in one frame, as many satellites have it. They are all as long: whoever listens counts them, and learns nothing else.
pub const FRAME_BYTES: usize = 223;
/// A key serves for that many frames: some ten seconds of radio.
pub const FRAMES_PER_KEY: u32 = 224;
/// What a frame holds once it is open.
pub const CONTENT_BYTES: usize = FRAME_BYTES - ADDED_BYTES;
const TAG_BYTES: usize = 6;
const HEAD_BYTES: usize = TAG_BYTES + size_of::<u16>() + size_of::<u32>();
pub const PIECE_BYTES: usize = CONTENT_BYTES - HEAD_BYTES;
/// A file that is larger once it is open is cut in tiles before it comes here.
const MOST_OPEN_BYTES: usize = 4 << 20;
const MOST_NAME_BYTES: usize = 100;
/// The satellite has little memory, and hours between two passes.
const LEVEL: i32 = 12;

/// Which file it is, and which version of it: the start of the SHA-256 of what goes down. A file that changed between two passes has another one, so
/// nobody puts the two halves of two files together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tag(pub [u8; TAG_BYTES]);

impl Tag {
    fn of(packed: &[u8]) -> Self {
        let mut tag = [0; TAG_BYTES];
        tag.iter_mut().zip(Sha256::digest(packed)).for_each(|(byte, hashed)| *byte = hashed);
        Self(tag)
    }

    pub fn from_digits(digits: &str) -> Option<Self> {
        Some(Self(hex::decode(digits).ok()?.try_into().ok()?))
    }

    pub fn digits(self) -> String {
        hex::encode(&self.0)
    }
}

/// A file as it goes down: its name and what it holds, compressed together.
#[derive(Debug, PartialEq, Eq)]
pub struct Segment {
    pub tag: Tag,
    packed: Vec<u8>,
}

impl Segment {
    pub fn pack(name: &str, bytes: &[u8]) -> Result<Self, String> {
        refuse_a_bad_name(name)?;
        if bytes.len() > MOST_OPEN_BYTES {
            return Err(format!("{name}: {MOST_OPEN_BYTES} bytes at most, cut it in tiles"));
        }
        let level = CompressionLevel::new(LEVEL).map_err(|error| error.to_string())?;
        let named = [name.as_bytes(), b"\n", bytes].concat();
        let packed = compress(&named, &EncoderOptions::new(level));
        Ok(Self { tag: Tag::of(&packed), packed })
    }

    /// Of the pieces that came, once they are all there. Gives the name and what the file holds.
    pub fn open(tag: Tag, packed: &[u8]) -> Result<(String, Vec<u8>), String> {
        if Tag::of(packed) != tag {
            return Err(format!("{}: these pieces are not those of one file", tag.digits()));
        }
        let limits = DecoderLimits::for_output((MOST_NAME_BYTES + 1 + MOST_OPEN_BYTES) as u64);
        let named = decompress(packed, &limits, None).map_err(|error| error.to_string())?;
        let end = named.iter().position(|letter| *letter == b'\n').ok_or("a file has no name")?;
        let name = str::from_utf8(&named[..end]).map_err(|error| error.to_string())?;
        refuse_a_bad_name(name)?;
        Ok((name.to_owned(), named[end + 1..].to_vec()))
    }

    pub fn parts(&self) -> u16 {
        parts_of(self.packed.len())
    }

    /// The content of a frame: which file, which part of it, how long it is in all, then the piece. The last one is filled with zeros.
    pub fn frame(&self, part: u16) -> [u8; CONTENT_BYTES] {
        let mut content = [0; CONTENT_BYTES];
        let piece = self.packed.chunks(PIECE_BYTES).nth(part.into()).unwrap_or_default();
        let length = u32::try_from(self.packed.len()).unwrap_or(u32::MAX);
        let head = [&self.tag.0[..], &part.to_be_bytes(), &length.to_be_bytes()].concat();
        let said = head.iter().chain(piece);
        content.iter_mut().zip(said).for_each(|(byte, said)| *byte = *said);
        content
    }
}

/// In how many frames a packed file of this length goes.
pub fn parts_of(length: usize) -> u16 {
    u16::try_from(length.div_ceil(PIECE_BYTES)).unwrap_or(u16::MAX)
}

/// The ground writes the file under this name: one that leads out of its folder is refused at both ends.
fn refuse_a_bad_name(name: &str) -> Result<(), String> {
    let is_allowed =
        |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_' | '.');
    let is_good = !name.is_empty()
        && !name.starts_with('.')
        && name.len() <= MOST_NAME_BYTES
        && name.chars().all(is_allowed);
    if is_good {
        return Ok(());
    }
    Err(format!("{name:?}: a file is called with letters, digits, `-`, `_` and `.`"))
}

/// What a frame says, once it is open.
#[derive(Debug, PartialEq, Eq)]
pub struct Piece {
    pub tag: Tag,
    pub part: u16,
    /// Of the whole packed file.
    pub length: u32,
    pub bytes: Vec<u8>,
}

impl Piece {
    pub fn read(content: &[u8]) -> Option<Self> {
        let (tag, rest) = content.split_first_chunk::<TAG_BYTES>()?;
        let (part, rest) = rest.split_first_chunk()?;
        let (length, bytes) = rest.split_first_chunk()?;
        let (part, length) = (u16::from_be_bytes(*part), u32::from_be_bytes(*length));
        let start = usize::from(part) * PIECE_BYTES;
        let left = usize::try_from(length).ok()?.checked_sub(start).filter(|left| *left > 0)?;
        // A compressed file is hardly ever larger than the file.
        if bytes.len() != PIECE_BYTES || length as usize > 2 * MOST_OPEN_BYTES {
            return None;
        }
        let bytes = bytes[..left.min(PIECE_BYTES)].to_vec();
        Some(Self { tag: Tag(*tag), part, length, bytes })
    }
}

/// The parts that are missing, from the first to the last of each run, both included.
pub type Runs = Vec<(u16, u16)>;

pub fn runs_of(parts: impl IntoIterator<Item = u16>) -> Runs {
    let mut runs: Runs = Vec::new();
    for part in parts {
        match runs.last_mut() {
            Some((_, last)) if last.checked_add(1) == Some(part) => *last = part,
            _ => runs.push((part, part)),
        }
    }
    runs
}

pub fn parts_in(runs: &Runs) -> impl Iterator<Item = u16> + '_ {
    runs.iter().flat_map(|(first, last)| *first..=*last)
}

/// What the ground says of a file that it heard of: which parts it lacks. None: it has the whole file, and the satellite may forget it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lack {
    pub tag: Tag,
    pub missing: Runs,
}

/// For one file. With more holes than that, the ground asks for all that is between the first and the last.
const MOST_RUNS: usize = 20;
const RUN_BYTES: usize = 2 * size_of::<u16>();
/// What an answer holds. They are all as long as a frame, whatever they say.
pub const ANSWER_BYTES: usize = CONTENT_BYTES - SALT_BYTES;

/// How many files it speaks of, then each of them: its tag, how many runs, and the runs.
pub fn write_answers(lacks: &[Lack]) -> Vec<[u8; ANSWER_BYTES]> {
    let mut answers: Vec<(u8, Vec<u8>)> = Vec::new();
    for lack in lacks {
        let said = lack.to_bytes();
        match answers.last_mut() {
            Some((count, answer)) if 1 + answer.len() + said.len() <= ANSWER_BYTES => {
                *count += 1; // the shortest has seven bytes: thirty at most
                answer.extend(said);
            }
            _ => answers.push((1, said)),
        }
    }
    let filled = answers.into_iter().map(|(count, said)| {
        let mut answer = [0; ANSWER_BYTES];
        answer.iter_mut().zip([count].into_iter().chain(said)).for_each(|(at, byte)| *at = byte);
        answer
    });
    filled.collect()
}

pub fn read_answer(answer: &[u8]) -> Option<Vec<Lack>> {
    let (count, mut rest) = answer.split_first()?;
    let mut lacks = Vec::new();
    for _ in 0..*count {
        let (lack, after) = Lack::read(rest)?;
        lacks.push(lack);
        rest = after;
    }
    Some(lacks)
}

impl Lack {
    fn to_bytes(&self) -> Vec<u8> {
        let runs = match (self.missing.first(), self.missing.last()) {
            (Some((first, _)), Some((_, last))) if self.missing.len() > MOST_RUNS => {
                vec![(*first, *last)]
            }
            _ => self.missing.clone(),
        };
        let mut said = self.tag.0.to_vec();
        said.push(runs.len() as u8); // twenty at most
        let ends = runs.iter().flat_map(|(first, last)| [first.to_be_bytes(), last.to_be_bytes()]);
        said.extend(ends.flatten());
        said
    }

    fn read(answer: &[u8]) -> Option<(Self, &[u8])> {
        let (tag, rest) = answer.split_first_chunk::<TAG_BYTES>()?;
        let (count, rest) = rest.split_first()?;
        let (runs, rest) = rest.split_at_checked(usize::from(*count) * RUN_BYTES)?;
        let (runs, _) = runs.as_chunks::<RUN_BYTES>();
        let missing = runs
            .iter()
            .map(|[a, b, c, d]| (u16::from_be_bytes([*a, *b]), u16::from_be_bytes([*c, *d])));
        Some((Self { tag: Tag(*tag), missing: missing.collect() }, rest))
    }
}
