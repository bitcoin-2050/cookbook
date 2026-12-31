//! On the ground: puts the frames together, writes the files that are whole, and says what is missing.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::key_files::KeptLine;
use crate::new_file::NewFile;
use crate::sealed::{Direction, Kept, Opener, SALT_BYTES, Sealer};
use crate::segments::{
    FRAME_BYTES, FRAMES_PER_KEY, Lack, PIECE_BYTES, Piece, Segment, Tag, parts_of, runs_of,
    write_answers,
};

/// The files that are whole.
const FILES: &str = "files";
/// The pieces of the others, a file for each.
const PIECES: &str = "pieces";
/// Without news for three days, a dozen passes, the pieces are those of a file that changed on board, or that went away: nothing completes them any
/// more. If the satellite goes on with it after all, it is told that they are missing.
const KEPT_WITHOUT_NEWS: Duration = Duration::from_secs(3 * 24 * 60 * 60);
/// The tags of the files that are whole, a line for each.
const WHOLE: &str = "whole";

pub struct Ground {
    folder: PathBuf,
    opener: Opener,
    /// Where the present key of what the satellite says is kept.
    kept: KeptLine,
    sealer: Sealer<KeptLine>,
    whole: BTreeSet<Tag>,
    pieces: BTreeMap<Tag, Pieces>,
}

/// What came of a file.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Pieces {
    /// Of the whole packed file.
    length: u32,
    parts: BTreeMap<u16, Vec<u8>>,
}

#[derive(Debug, Default)]
pub struct Heard {
    /// The names of the files that are whole since this pass.
    pub files: Vec<String>,
    /// How many files lack a part, those that this pass did not speak of included.
    pub incomplete: usize,
    /// Frames that the satellite did not make, that were changed, or that came already.
    pub refused: usize,
    /// To send up, one frame each.
    pub answers: Vec<Vec<u8>>,
}

impl Ground {
    /// `key_file` is the key of the satellite, and `folder` receives its files.
    pub fn open(key_file: &Path, folder: &Path) -> Result<Self, Box<dyn Error>> {
        let (line, kept) = KeptLine::beside(key_file, Direction::FromDevice, FRAMES_PER_KEY)?;
        let opener = Opener::new(line);
        let (line, answering) = KeptLine::beside(key_file, Direction::ToDevice, FRAMES_PER_KEY)?;
        let sealer = Sealer::new(line, answering);
        for inside in [FILES, PIECES] {
            fs::create_dir_all(folder.join(inside))?;
        }
        let mut ground = Self {
            folder: folder.to_owned(),
            opener,
            kept,
            sealer,
            whole: read_whole(&folder.join(WHOLE))?,
            pieces: BTreeMap::new(),
        };
        ground.read_pieces()?;
        Ok(ground)
    }

    /// Takes what the radio heard, frame after frame, and writes all of it before it answers.
    pub fn hear(&mut self, radio: &[u8]) -> Result<Heard, Box<dyn Error>> {
        let mut heard = Heard::default();
        let mut spoken_of = BTreeSet::new();
        for frame in radio.chunks(FRAME_BYTES) {
            let piece = self.opener.open(frame).ok().and_then(|content| Piece::read(&content));
            match piece {
                Some(piece) => {
                    spoken_of.insert(piece.tag);
                    self.take(piece);
                }
                None => heard.refused += 1,
            }
        }
        for tag in &spoken_of {
            heard.files.extend(self.put_together(*tag)?);
        }
        self.write_pieces(&spoken_of)?;
        // In this order: cut before this line, the same frames are taken again.
        self.kept.write(self.opener.saved())?;

        heard.incomplete = self.pieces.len();
        let lacks: Vec<Lack> = spoken_of.iter().map(|tag| self.lack(*tag)).collect();
        for answer in write_answers(&lacks) {
            let mut salt = [0; SALT_BYTES];
            getrandom::fill(&mut salt)?;
            heard.answers.push(self.sealer.seal_salted(salt, &answer)?);
        }
        Ok(heard)
    }

    fn take(&mut self, piece: Piece) {
        if self.whole.contains(&piece.tag) {
            return; // the satellite did not hear our last answer
        }
        let pieces = self.pieces.entry(piece.tag).or_default();
        pieces.length = piece.length;
        pieces.parts.insert(piece.part, piece.bytes);
    }

    /// Writes the file if it is whole, and gives its name.
    fn put_together(&mut self, tag: Tag) -> Result<Option<String>, Box<dyn Error>> {
        let Some(pieces) = self.pieces.get_mut(&tag).filter(|pieces| pieces.is_whole()) else {
            return Ok(None);
        };
        let packed: Vec<u8> = pieces.parts.values().flatten().copied().collect();
        let Ok((name, bytes)) = Segment::open(tag, &packed) else {
            pieces.parts.clear(); // the disk has changed one of them: all are asked again
            return Ok(None);
        };
        let mut file = NewFile::in_place_of(&self.folder.join(FILES).join(&name))?;
        file.write_all(&bytes)?;
        file.replace()?;
        self.pieces.remove(&tag);
        self.whole.insert(tag);
        let tags: String = self.whole.iter().map(|tag| tag.digits() + "\n").collect();
        let mut whole = NewFile::in_place_of(&self.folder.join(WHOLE))?;
        whole.write_all(tags.as_bytes())?;
        whole.replace()?;
        Ok(Some(name))
    }

    fn lack(&self, tag: Tag) -> Lack {
        let missing = self.pieces.get(&tag).map(|pieces| {
            runs_of((0..pieces.count()).filter(|part| !pieces.parts.contains_key(part)))
        });
        Lack { tag, missing: missing.unwrap_or_default() }
    }

    fn piece_file(&self, tag: Tag) -> PathBuf {
        self.folder.join(PIECES).join(tag.digits())
    }

    /// The length of the whole, then each part with its number.
    fn write_pieces(&self, tags: &BTreeSet<Tag>) -> std::io::Result<()> {
        for tag in tags {
            let path = self.piece_file(*tag);
            let Some(pieces) = self.pieces.get(tag) else {
                match fs::remove_file(&path) {
                    Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                    _ => continue, // it is whole
                }
            };
            let mut file = NewFile::in_place_of(&path)?;
            file.write_all(&pieces.length.to_be_bytes())?;
            for (part, bytes) in &pieces.parts {
                file.write_all(&part.to_be_bytes())?;
                file.write_all(bytes)?;
            }
            file.replace()?;
        }
        Ok(())
    }

    /// What a pass of before left. A file that is damaged is as if it was not there: its pieces are asked again.
    fn read_pieces(&mut self) -> Result<(), Box<dyn Error>> {
        for entry in fs::read_dir(self.folder.join(PIECES))? {
            let entry = entry?;
            let (path, written) = (entry.path(), entry.metadata()?.modified()?);
            if written.elapsed().is_ok_and(|silence| silence > KEPT_WITHOUT_NEWS) {
                fs::remove_file(&path)?;
                continue;
            }
            let tag = path.file_name().and_then(|name| Tag::from_digits(name.to_str()?));
            let Some(tag) = tag.filter(|tag| !self.whole.contains(tag)) else { continue };
            if let Some(pieces) = Pieces::from_bytes(&fs::read(&path)?) {
                self.pieces.insert(tag, pieces);
            }
        }
        Ok(())
    }
}

impl Pieces {
    fn count(&self) -> u16 {
        parts_of(self.length as usize)
    }

    fn is_whole(&self) -> bool {
        self.parts.len() == usize::from(self.count())
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (length, mut rest) = bytes.split_first_chunk()?;
        let mut pieces = Self { length: u32::from_be_bytes(*length), parts: BTreeMap::new() };
        while let Some((part, after)) = rest.split_first_chunk() {
            let part = u16::from_be_bytes(*part);
            let left = (pieces.length as usize).checked_sub(usize::from(part) * PIECE_BYTES)?;
            let (piece, after) = after.split_at_checked(left.min(PIECE_BYTES))?;
            pieces.parts.insert(part, piece.to_vec());
            rest = after;
        }
        rest.is_empty().then_some(pieces)
    }
}

fn read_whole(file: &Path) -> Result<BTreeSet<Tag>, String> {
    let text = match fs::read_to_string(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(BTreeSet::new()),
        text => text.map_err(|error| format!("{}: {error}", file.display()))?,
    };
    let tags = text.lines().map(Tag::from_digits).collect::<Option<_>>();
    tags.ok_or_else(|| format!("{}: it was changed", file.display()))
}
