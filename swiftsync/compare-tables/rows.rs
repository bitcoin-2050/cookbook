//! Where the rows of a CSV table end, as RFC 4180 says: a cell between quotes may have commas, and go on several lines. What may be read in
//! two ways is refused: two tables that differ must never be taken for the same.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::ops::{ControlFlow, Range};

use crate::copy::ReadFrom;

const BUFFER_BYTES: usize = 64 << 10;
/// What stands between two cells: a semicolon in half of Europe, a tab or a bar in what some databases write.
const SEPARATORS: [u8; 4] = *b",;\t|";

/// What is said of a row that may be read in two ways.
const NEVER_CLOSES: &str = "a quote opens a cell, and never closes";
const GOES_ON: &str =
    "a cell goes on after the quote that closes it: a quote of the text is written twice";
const LONE_QUOTE: &str = "a quote opens in the middle of a cell, and does not close on this line";
const ENDS_WITH_A_BACKSLASH: &str =
    "it ends with `\\`, as a cell does in some databases when it goes on, on the next line";

/// What ends a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The end of a line, unless it is in a cell between quotes.
    Csv,
    /// The end of each line, whatever is in it.
    Lines,
}

/// Why a table is not read.
#[derive(Debug)]
pub enum Refusal {
    Unreadable(io::Error),
    /// It may be read in two ways. `row_start` is the place of the row in the file.
    Unclear {
        row_start: u64,
        words: String,
    },
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::Unreadable(error)
    }
}

/// Where a byte stands in its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    CellStart,
    Plain,
    Quoted,
    /// The quote before this byte closes its cell, or is the first half of a quote of the text, written twice.
    AfterQuote,
}

impl Position {
    /// Where the next byte stands. `None` when a cell goes on after the quote that closes it.
    fn after(self, byte: u8) -> Option<Self> {
        match (self, byte) {
            (Self::Quoted, b'"') => Some(Self::AfterQuote),
            (Self::Quoted, _) | (Self::CellStart | Self::AfterQuote, b'"') => Some(Self::Quoted),
            (_, byte) if SEPARATORS.contains(&byte) => Some(Self::CellStart),
            (Self::AfterQuote, b'\r' | b'\n') => Some(Self::AfterQuote),
            (Self::AfterQuote, _) => None,
            _ => Some(Self::Plain),
        }
    }
}

/// Reads the rows of a table one after the other.
pub struct RowReader<'file> {
    source: BufReader<ReadFrom<'file>>,
    form: Form,
    /// The place in the file of the next row.
    pub place: u64,
}

impl<'file> RowReader<'file> {
    /// A row must start at this place.
    pub fn new(file: &'file File, form: Form, place: u64) -> Self {
        let source = BufReader::with_capacity(BUFFER_BYTES, ReadFrom { file, place });
        Self { source, form, place }
    }

    /// Puts the next row in the place of what `row` holds, without the end of its line. False when there is none left.
    pub fn read_row(&mut self, row: &mut Vec<u8>) -> Result<bool, Refusal> {
        row.clear();
        let (row_start, mut position) = (self.place, Position::CellStart);
        loop {
            let line_start = row.len();
            let length = self.source.read_until(b'\n', row)?;
            if length == 0 {
                let is_over = position != Position::Quoted;
                return if is_over { Ok(false) } else { Err(unclear(row_start, NEVER_CLOSES)) };
            }
            self.place += length as u64;
            let line = &row[line_start..];
            // Without a quote, whatever is open stays open.
            if self.form == Form::Csv && line.contains(&b'"') {
                for byte in line {
                    position = position.after(*byte).ok_or_else(|| unclear(row_start, GOES_ON))?;
                }
            }
            if position != Position::Quoted {
                row.truncate(without_its_end(row).len());
                return Ok(true);
            }
        }
    }
}

/// A table written on Windows ends its lines another way, and holds the same rows. The last line may have half of its end.
fn without_its_end(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// What tells whether a row was cut in the middle of a cell.
#[derive(Debug, Clone, Copy)]
struct Shape {
    /// The place of the row in the file.
    start: u64,
    position: Position,
    /// Outside quotes, for each of `SEPARATORS`.
    separator_counts: [usize; SEPARATORS.len()],
    /// Quotes of a cell that has none around it: `5" disk`.
    lone_quote_count: usize,
    /// Two backslashes are one of the text.
    has_an_open_backslash: bool,
    is_empty: bool,
}

impl Shape {
    fn starting_at(start: u64) -> Self {
        Self {
            start,
            position: Position::CellStart,
            separator_counts: [0; SEPARATORS.len()],
            lone_quote_count: 0,
            has_an_open_backslash: false,
            is_empty: true,
        }
    }

    /// Adds bytes of the row, up to one that may change something.
    fn add_text(&mut self, bytes: &[u8]) -> usize {
        if !matches!(self.position, Position::Plain | Position::Quoted) {
            return 0;
        }
        let length = bytes.iter().position(|byte| !IS_TEXT[usize::from(*byte)]);
        let length = length.unwrap_or(bytes.len());
        self.has_an_open_backslash &= length == 0;
        length
    }

    /// Adds the next byte of the row, any but its end.
    fn add(&mut self, byte: u8) -> Result<(), Refusal> {
        if self.position != Position::Quoted {
            if let Some(number) = SEPARATORS.iter().position(|separator| *separator == byte) {
                self.separator_counts[number] += 1;
            }
            self.lone_quote_count += usize::from(self.position == Position::Plain && byte == b'"');
        }
        // On Windows, it stands before the end of the line.
        if byte != b'\r' {
            self.has_an_open_backslash = byte == b'\\' && !self.has_an_open_backslash;
            self.is_empty = false;
        }
        self.position = self.position.after(byte).ok_or_else(|| unclear(self.start, GOES_ON))?;
        Ok(())
    }
}

/// The bytes that change nothing inside a cell: most of them.
const IS_TEXT: [bool; 256] = {
    let mut is_text = [true; 256];
    let mut others: &[u8] = b",;\t|\"\\\r\n";
    while let [byte, rest @ ..] = others {
        is_text[*byte as usize] = false;
        others = rest;
    }
    is_text
};

/// Shows the rows that start between two places, until `see` breaks. It keeps none: a cell that never closes may be as long as the file. Gives the
/// place of the row that follows.
fn for_each_shape(
    file: &File,
    rows: Range<u64>,
    mut see: impl FnMut(&Shape) -> Result<ControlFlow<()>, Refusal>,
) -> Result<u64, Refusal> {
    let source = ReadFrom { file, place: rows.start };
    let mut source = BufReader::with_capacity(BUFFER_BYTES, source);
    let (mut place, mut shape) = (rows.start, Shape::starting_at(rows.start));
    while shape.start < rows.end {
        let bytes = source.fill_buf()?;
        if bytes.is_empty() {
            if shape.position == Position::Quoted {
                return Err(unclear(shape.start, NEVER_CLOSES));
            }
            // The last line may have no end.
            if !shape.is_empty {
                let _ = see(&shape)?;
            }
            return Ok(place);
        }
        let (length, mut rest) = (bytes.len(), bytes);
        loop {
            let text = shape.add_text(rest);
            place += text as u64;
            let Some((byte, after)) = rest[text..].split_first() else { break };
            (rest, place) = (after, place + 1);
            if *byte != b'\n' || shape.position == Position::Quoted {
                shape.add(*byte)?;
                continue;
            }
            let is_enough = !shape.is_empty && see(&shape)?.is_break();
            shape = Shape::starting_at(place);
            if is_enough || place >= rows.end {
                return Ok(place);
            }
        }
        source.consume(length);
    }
    Ok(place)
}

fn unclear(row_start: u64, words: &str) -> Refusal {
    Refusal::Unclear { row_start, words: words.to_owned() }
}

/// How many cells the rows of a table have, as its first one says.
#[derive(Debug, Clone, Copy, Default)]
pub struct Columns {
    first: [usize; SEPARATORS.len()],
}

/// For each of `SEPARATORS`, whether every row has as many as the first one. That of the table is always so; the commas of a text are not.
#[derive(Debug, Clone, Copy)]
pub struct Separators([bool; SEPARATORS.len()]);

impl Separators {
    pub fn keep(&mut self, others: Self) {
        for (is_even, other) in self.0.iter_mut().zip(others.0) {
            *is_even &= other;
        }
    }

    pub fn are_none(self) -> bool {
        !self.0.contains(&true)
    }
}

impl Columns {
    pub fn of(file: &File) -> Result<Self, Refusal> {
        let mut columns = Self::default();
        for_each_shape(file, 0..u64::MAX, |shape| {
            columns.first = shape.separator_counts;
            Ok(ControlFlow::Break(()))
        })?;
        Ok(columns)
    }

    /// In a table of one column, an empty line is a row with nothing in it. In any other, it is no row.
    pub fn is_one(&self) -> bool {
        self.first.iter().all(|count| *count == 0)
    }

    pub fn separators(&self) -> Separators {
        Separators(self.first.map(|count| count > 0))
    }

    /// Refuses the rows that start between two places when a cell of several lines may have been cut. A cell that is cut makes two rows that lack
    /// cells, or one of them: where each row has as many as the first, and two at least, none was cut. Gives the place of the row that follows.
    pub fn check(&self, file: &File, rows: Range<u64>) -> Result<(u64, Separators), Refusal> {
        let mut separators = self.separators();
        let next = for_each_shape(file, rows, |shape| {
            let above = separators;
            for ((is_even, count), first) in
                separators.0.iter_mut().zip(shape.separator_counts).zip(self.first)
            {
                *is_even &= count == first;
            }
            match self.doubt_about(shape, above, separators) {
                Some(doubt) => Err(unclear(shape.start, &doubt)),
                None => Ok(ControlFlow::Continue(())),
            }
        })?;
        Ok((next, separators))
    }

    /// Why this row may be a piece of one. The separators are those that the rows above it have in common, and those that are left with it.
    fn doubt_about(&self, shape: &Shape, above: Separators, left: Separators) -> Option<String> {
        if shape.has_an_open_backslash {
            return Some(ENDS_WITH_A_BACKSLASH.to_owned());
        }
        if self.is_one() && shape.lone_quote_count % 2 == 1 {
            return Some(LONE_QUOTE.to_owned());
        }
        let has_the_cells =
            if self.is_one() { shape.separator_counts == self.first } else { !left.are_none() };
        (!has_the_cells).then(|| self.words_for(shape, above))
    }

    fn words_for(&self, shape: &Shape, above: Separators) -> String {
        let (here, first) = (&shape.separator_counts, &self.first);
        let of_the_table = |number: &usize| (above.0[*number], first[*number], here[*number]);
        let separator = (0..SEPARATORS.len()).max_by_key(of_the_table).unwrap_or(0);
        let (here, first) = (here[separator] + 1, first[separator] + 1);
        let cells = if here == 1 { "cell" } else { "cells" };
        format!("this row has {here} {cells}, and the first one has {first}")
    }
}
