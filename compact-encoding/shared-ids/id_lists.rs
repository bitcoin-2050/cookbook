//! Long lists of identifiers in small files, and what two of them share. Neither is ever held in memory.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cmp::Ordering;
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, Write};
use std::mem;
use std::num::{IntErrorKind, ParseIntError};
use std::path::Path;

use bitcoin2050_compact_encoding::{Leb128Error, read_leb128_from, write_leb128};
use bitcoin2050_zstd::CompressionLevel;
use bitcoin2050_zstd::stream::{read::Decoder, write::Encoder};

use crate::new_file::NewFile;

/// What a list being read holds in memory.
const PIECE_BYTES: usize = 64 * 1024;
/// An invisible sign that Excel puts at the start of a text.
const EXCEL_MARK: char = '\u{feff}';
/// What a list starts with. No identifier adds nothing to the one before: further on, this can only be the start of another list.
const START: u64 = 0;

/// Packs a text with one identifier a line, the smallest first. The list takes its name once it is whole, and never that of another file.
pub fn pack_file(text: &Path, list: &Path) -> Result<u64, Box<dyn Error>> {
    let lines = File::open(text).map_err(|error| format!("{}: {error}", text.display()))?;
    let mut new = NewFile::create(list)?;
    let count = pack(BufReader::new(lines), BufWriter::new(&mut new))
        .map_err(|error| format!("{}, {error}", text.display()))?;
    if count == 0 {
        // With an empty list of those who want no letter, everybody would get one.
        let words = "there is no identifier in it: did it come whole?";
        return Err(format!("{}: {words}", text.display()).into());
    }
    new.keep()?;
    Ok(count)
}

/// Writes what each identifier adds to the one before. zstd makes it smaller still, and ends it with a checksum.
pub fn pack(lines: impl BufRead, list: impl Write) -> Result<u64, Box<dyn Error>> {
    let mut list = Encoder::new(list, CompressionLevel::DEFAULT);
    let mut bytes = Vec::new();
    write_leb128(&mut bytes, START);
    let mut last = None;
    let mut count = 0;
    for (number, line) in (1..).zip(lines.lines()) {
        let line = line.map_err(|error| format!("line {number}: {error}"))?;
        let line = line.trim_start_matches(EXCEL_MARK).trim();
        if line.is_empty() {
            continue;
        }
        let identifier: u64 = line.parse().map_err(|error: ParseIntError| match error.kind() {
            IntErrorKind::PosOverflow => {
                format!("line {number}: {line} is too large: a number goes up to {}", u64::MAX)
            }
            _ => format!("line {number}: {line:?} is not a whole number"),
        })?;
        if last.is_some_and(|last| identifier <= last) {
            return Err(format!("line {number}: {identifier} must come before, and once").into());
        }
        count += 1;
        write_leb128(&mut bytes, identifier - last.unwrap_or(0));
        list.write_all(&bytes)?;
        bytes.clear();
        last = Some(identifier);
    }
    list.write_all(&bytes)?; // the start of a list that has nothing else
    list.finish()?.flush()?;
    Ok(count)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    FirstOnly,
    Both,
    SecondOnly,
}

/// Opens a list, and reads it once to its end: its checksum is there. Not one identifier comes out of a list that is damaged.
pub fn open(path: &Path) -> Result<Identifiers<Decoder<'static, File>>, Box<dyn Error>> {
    let name = path.display().to_string();
    let mut file = File::open(path).map_err(|error| format!("{name}: {error}"))?;
    let mut whole = Identifiers::new(&name, Decoder::new(file.try_clone()?));
    while whole.next()?.is_some() {}
    file.rewind()?;
    Ok(Identifiers::new(&name, Decoder::new(file)))
}

/// Walks both lists together, always moving on in the one that is behind, and says where each identifier is.
pub fn compare(
    mut first: Identifiers<impl Read>,
    mut second: Identifiers<impl Read>,
    mut found: impl FnMut(Place, u64) -> Result<(), Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let (mut left, mut right) = (first.next()?, second.next()?);
    loop {
        let order = match (left, right) {
            (None, None) => return Ok(()),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (Some(left), Some(right)) => left.cmp(&right),
        };
        let (place, identifier) = match order {
            Ordering::Less => (Place::FirstOnly, left),
            Ordering::Equal => (Place::Both, left),
            Ordering::Greater => (Place::SecondOnly, right),
        };
        if let Some(identifier) = identifier {
            found(place, identifier)?;
        }
        if order != Ordering::Greater {
            left = first.next()?;
        }
        if order != Ordering::Less {
            right = second.next()?;
        }
    }
}

/// The identifiers of a packed list, one after the other.
pub struct Identifiers<Source> {
    /// For the errors: two lists are read together.
    name: String,
    /// A piece at a time, and the numbers one by one out of it.
    source: BufReader<Source>,
    last: Option<u64>,
    is_started: bool,
}

impl<Source: Read> Identifiers<Source> {
    pub fn new(name: &str, source: Source) -> Self {
        let source = BufReader::with_capacity(PIECE_BYTES, source);
        Self { name: name.to_owned(), source, last: None, is_started: false }
    }

    /// The next one, or `None` at the end of the list.
    pub fn next(&mut self) -> Result<Option<u64>, String> {
        self.read_next().map_err(|error| format!("{}: {error}", self.name))
    }

    fn read_next(&mut self) -> Result<Option<u64>, Box<dyn Error>> {
        if !mem::replace(&mut self.is_started, true) && self.read_step()? != Some(START) {
            return Err("this is not a list of identifiers".into());
        }
        let Some(step) = self.read_step()? else {
            return Ok(None);
        };
        // Two lists put end to end would go on from the last identifier of the first one, and give some that nobody has.
        if step == START && self.last.is_some() {
            return Err(
                "another list starts in the middle: sort their texts into one, and pack it".into(),
            );
        }
        let identifier =
            self.last.unwrap_or(0).checked_add(step).ok_or("an identifier too large")?;
        self.last = Some(identifier);
        Ok(Some(identifier))
    }

    fn read_step(&mut self) -> Result<Option<u64>, Box<dyn Error>> {
        read_leb128_from(&mut self.source).map_err(|error| {
            match error.get_ref().and_then(|reason| reason.downcast_ref()) {
                Some(Leb128Error::Truncated) => "the list ends in the middle of a number".into(),
                _ => error.into(),
            }
        })
    }
}
