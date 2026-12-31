//! The rows of a CSV table, as spreadsheets write them: between quotes, a cell may have commas and several lines.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::borrow::Cow;
use std::collections::HashSet;
use std::error::Error;
use std::num::NonZeroUsize;
use std::ops::Range;

use unicode_normalization::{UnicodeNormalization, is_nfc};

use crate::every_processor::on_every_processor;

/// Excel writes it before a table in UTF-8, and nobody sees it. A table that went through several programs may have two, and one made of two
/// files put end to end has one in its middle.
const BYTE_ORDER_MARK: char = '\u{feff}';
/// A semicolon in half of Europe.
const SEPARATORS: [char; 3] = [',', ';', '\t'];
/// Said as the separator of a table of a single column: each line is one cell, with the commas of its text.
pub const NOTHING_BETWEEN: char = '\n';
/// What `Row::text` has between its cells.
const OUR_SEPARATOR: char = ',';
/// Three hundred pages of text. The format takes a million bytes for all the pieces of a row, with a mark before each.
const LONGEST_ROW_BYTES: usize = 999_000;
/// What a processor reads at once: some thousands of rows.
const PART_BYTES: usize = 256 << 10;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Row {
    /// What names it: its first cell, without its quotes, or its first cells as they are in the text.
    pub key: Vec<u8>,
    /// The whole row, with commas, and quotes where they are needed. It ends with its last cell that is not empty.
    pub text: Vec<u8>,
    /// How many cells there are in this text.
    pub cell_count: usize,
    /// Whether it stays above the others: the titles, and a heading above them.
    pub is_on_top: bool,
}

/// How a table is read. The first two change its seal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    /// How many lines stay on top: two for a heading and the titles, none for a table without titles. Empty lines do not count. When nobody said it,
    /// one for the titles.
    pub top_count: Option<usize>,
    /// How many cells name a row, from the first one. No two rows may have the same ones.
    pub key_count: NonZeroUsize,
    /// What is between the cells. When nobody said it, the lines on top tell.
    pub separator: Option<char>,
}

impl Default for Form {
    fn default() -> Self {
        Self { top_count: None, key_count: NonZeroUsize::MIN, separator: None }
    }
}

/// The rows, the titles first, all written in one way. So a table gives the same ones whatever the spreadsheet that saved it: with
/// semicolons, with quotes around each text, on Windows or on Linux, with empty lines too many, above the titles as well, with empty cells
/// at the end of a row, that some write and others do not, and with accents that are letters of their own.
pub fn rows_of(table: &[u8], form: &Form) -> Result<Vec<Row>, Box<dyn Error>> {
    let text = str::from_utf8(table).map_err(|error| {
        let line_number = 1 + lines_in(&table[..error.valid_up_to()]);
        format!("line {line_number}: a letter is not in UTF-8: save the table as \"CSV UTF-8\"")
    })?;
    let text = text.trim_start_matches(BYTE_ORDER_MARK);
    let top_count = form.top_count.unwrap_or(1);
    let separator = match form.separator {
        Some(separator) => Some(separator),
        None => separator_of(text, top_count)?,
    };
    // Said, the lines on top are known: what they do not tell would give another seal, and nobody would know why.
    let is_untold = separator.is_none() && form.top_count.is_some_and(|count| count > 0);
    if is_untold && has_cells_below_the_first_line(text) {
        return Err("the lines on top do not tell what is between the cells, and a line below has a `,`, a `;` or a tab: say it last: `comma`, \
                    `semicolon` or `tab`, or `nothing` where each line is one cell"
            .into());
    }
    let table = Table { text, separator, key_count: form.key_count };
    let reading = read(&table, top_count)?;
    refuse_a_piece_of_a_row(&reading, top_count)?;
    refuse_a_key_wider_than_the_table(&reading, form.key_count.get())?;
    let Reading { rows, lines, .. } = reading;
    refuse_a_key_said_twice(&rows, &lines)?;
    // The wrong choice would give another seal, and nobody would know why.
    let nobody_said = form.top_count.is_none();
    if nobody_said && rows[0].cell_count == 1 && has_cells_below_the_first_line(text) {
        return Err("the first line has a single cell, and a line below has more. How many lines stay on top? Say it last: 2 \
                    for a heading and the titles, 1 for the titles alone"
            .into());
    }
    Ok(rows)
}

/// Read with a separator that is not its own, a table has one cell a line: it would be sealed so, and that seal is of another table.
fn refuse_a_key_wider_than_the_table(reading: &Reading, key_count: usize) -> Result<(), String> {
    let widest = reading.given_counts.iter().copied().max().unwrap_or(0);
    if widest < key_count {
        let cells = if widest == 1 { "cell" } else { "cells" };
        return Err(format!(
            "{key_count} cells name a row, and the longest row has {widest} {cells}: is the separator the right one?"
        ));
    }
    Ok(())
}

/// The texts of rows of ours, one a line. Their separator is known: a heading alone says nothing of it.
pub fn rows_written_here(texts: &[u8], top_count: usize) -> Result<Vec<Row>, Box<dyn Error>> {
    let text = str::from_utf8(texts)?;
    let table = Table { text, separator: Some(OUR_SEPARATOR), key_count: NonZeroUsize::MIN };
    Ok(read(&table, top_count)?.rows)
}

/// The cells of a row, without their quotes.
pub fn cells_of(row: &Row) -> Vec<String> {
    let text = String::from_utf8_lossy(&row.text);
    let cells = next_row(&text, Some(OUR_SEPARATOR)).map(|(cells, _)| cells).unwrap_or_default();
    cells.into_iter().map(Cow::into_owned).collect()
}

/// A text, and what tells its rows.
struct Table<'text> {
    text: &'text str,
    separator: Option<char>,
    key_count: NonZeroUsize,
}

/// Every row, and the line of each.
fn read(table: &Table<'_>, top_count: usize) -> Result<Reading, Box<dyn Error>> {
    let mut whole = Reading::default();
    while whole.rows.len() < top_count.max(1) && whole.end < table.text.len() {
        whole.read_next(table).map_err(|refused| refused.in_words(0))?;
    }
    let mut top_bytes = 0;
    for (row, line) in whole.rows.iter_mut().zip(&whole.lines).take(top_count) {
        row.is_on_top = true;
        top_bytes += row.text.len() + 1;
        // They are kept as one row.
        if top_bytes > LONGEST_ROW_BYTES {
            return Err(Refused::too_long(*line).in_words(0).into());
        }
    }

    // Each part is read as if a row started there. That is known once the parts before are read: a cell of several lines may go on in the next part,
    // and that one is then read again, from where the row ends.
    let parts = parts_of(table.text, whole.end);
    let readings = on_every_processor(&parts, |part| rows_in(table, part.clone()));
    for (part, reading) in parts.into_iter().zip(readings) {
        let is_right = part.start == whole.end;
        let reading = if is_right { reading } else { rows_in(table, whole.end..part.end) };
        whole.add(reading.map_err(|refused| refused.in_words(whole.line_count))?);
    }
    if whole.rows.is_empty() {
        return Err("this table is empty".into());
    }
    Ok(whole)
}

/// Rows that follow one another.
#[derive(Default)]
struct Reading {
    rows: Vec<Row>,
    /// The line where each of them starts, 0 for the first line of this reading.
    lines: Vec<usize>,
    /// How many cells each of them has in the table, the empty ones at its end included.
    given_counts: Vec<usize>,
    line_count: usize,
    /// The place in the table of what follows them.
    end: usize,
}

impl Reading {
    /// An empty row counts for nothing.
    fn read_next(&mut self, table: &Table<'_>) -> Result<(), Refused> {
        let (rest, line) = (&table.text[self.end..], self.line_count);
        // Before any row, as two tables put end to end have one in the middle, and between the quotes of its first cell as well.
        let (mut cells, after) =
            next_row(rest.trim_start_matches(BYTE_ORDER_MARK), table.separator)
                .map_err(|words| Refused { line, words: words.to_owned() })?;
        if cells[0].starts_with(BYTE_ORDER_MARK) {
            cells[0] = cells[0].trim_start_matches(BYTE_ORDER_MARK).to_owned().into();
        }
        let given_count = cells.len();
        without_the_empty_end(&mut cells);
        let cells: Cells<'_> = cells.into_iter().map(composed).collect();
        if !cells.is_empty() {
            let (key, text) = (key_of(&cells, table.key_count), written(&cells).into_bytes());
            if text.len() > LONGEST_ROW_BYTES {
                return Err(Refused::too_long(line));
            }
            self.rows.push(Row { key, text, cell_count: cells.len(), is_on_top: false });
            self.lines.push(line);
            self.given_counts.push(given_count);
        }
        self.line_count += lines_in(&rest.as_bytes()[..rest.len() - after.len()]);
        self.end = table.text.len() - after.len();
        Ok(())
    }

    fn add(&mut self, next: Self) {
        self.rows.extend(next.rows);
        self.lines.extend(next.lines.iter().map(|line| self.line_count + line));
        self.given_counts.extend(next.given_counts);
        self.line_count += next.line_count;
        self.end = next.end;
    }
}

fn without_the_empty_end(cells: &mut Cells<'_>) {
    while cells.last().is_some_and(|cell| cell.is_empty()) {
        cells.pop();
    }
}

fn key_of(cells: &Cells<'_>, key_count: NonZeroUsize) -> Vec<u8> {
    if key_count == NonZeroUsize::MIN {
        return cells[0].as_bytes().to_vec();
    }
    let mut names: Cells<'_> = cells.iter().take(key_count.get()).cloned().collect();
    without_the_empty_end(&mut names);
    written(&names).into_bytes()
}

/// Why a row is refused, and its line, 0 for the first one that was read.
struct Refused {
    line: usize,
    words: String,
}

impl Refused {
    fn too_long(line: usize) -> Self {
        Self { line, words: format!("this row is longer than {LONGEST_ROW_BYTES} bytes") }
    }

    fn in_words(self, lines_before: usize) -> String {
        format!("line {}: {}", lines_before + self.line + 1, self.words)
    }
}

/// The table below its first rows, in parts that each start with a line.
fn parts_of(table: &str, mut start: usize) -> Vec<Range<usize>> {
    let mut parts = Vec::new();
    while start < table.len() {
        let rest = &table.as_bytes()[start..];
        let far = rest.iter().skip(PART_BYTES).position(|byte| *byte == b'\n');
        let end = far.map_or(table.len(), |place| start + PART_BYTES + place + 1);
        parts.push(start..end);
        start = end;
    }
    parts
}

/// The rows that start in this part. The last one may end after it.
fn rows_in(table: &Table<'_>, part: Range<usize>) -> Result<Reading, Refused> {
    let mut reading = Reading { end: part.start, ..Reading::default() };
    while reading.end < part.end {
        reading.read_next(table)?;
    }
    Ok(reading)
}

/// A text of several lines without quotes around it is cut, and nobody can say to which row its second line belongs: two rows could exchange the ends of
/// their notes, and the table would have the same seal.
///
/// The two pieces of a row have one cell more than the row, together. So two rows that follow each other are never pieces of one when they have more
/// than that, as all do in a table whose rows are whole. A table of a single column has a row a line.
fn refuse_a_piece_of_a_row(reading: &Reading, top_count: usize) -> Result<(), String> {
    let counts = &reading.given_counts;
    let most = counts.iter().copied().max().unwrap_or(0);
    if most < 2 {
        return Ok(());
    }
    // Somebody said that the lines on top are whole.
    let first = top_count.saturating_sub(1);
    let pairs = counts.windows(2).enumerate().skip(first);
    let Some((above, _)) = { pairs }.find(|(_, pair)| pair.iter().sum::<usize>() <= most + 1)
    else {
        return Ok(());
    };
    let short = if counts[above] < counts[above + 1] { above } else { above + 1 };
    let longest = counts.iter().position(|count| *count == most).unwrap_or(0);
    let line_of = |row: usize| reading.lines[row] + 1;
    let cells = if counts[short] == 1 { "cell" } else { "cells" };
    Err(format!(
        "line {}: this row has {} {cells}, and line {} has {most}: it may be a piece of the row above or below. Put a text of several lines \
         between quotes, and write what separates the cells even where the last ones are empty",
        line_of(short),
        counts[short],
        line_of(longest),
    ))
}

fn refuse_a_key_said_twice(rows: &[Row], lines: &[usize]) -> Result<(), String> {
    let mut keys = HashSet::with_capacity(rows.len());
    // The titles may look like a row: they are not one.
    let below = rows.iter().zip(lines).filter(|(row, _)| !row.is_on_top);
    for (row, line) in below {
        if !keys.insert(&row.key) {
            let key = String::from_utf8_lossy(&row.key);
            let key = if key.is_empty() { "an empty cell" } else { &key };
            return Err(format!("line {}: another row starts with {key} too", line + 1));
        }
    }
    Ok(())
}

fn lines_in(text: &[u8]) -> usize {
    text.split(|byte| *byte == b'\n').count() - 1
}

/// The lines on top say which one the table has, and without them all the rows do. `None` when it has a single column.
fn separator_of(table: &str, top_count: usize) -> Result<Option<char>, String> {
    let (who, top_count) =
        if top_count == 0 { ("rows", usize::MAX) } else { ("titles", top_count) };
    let (mut found, mut line_count, mut is_empty) = (None, 0, true);
    for letter in letters_outside_quotes(table) {
        match letter {
            '\n' if !is_empty => {
                line_count += 1;
                is_empty = true;
                if line_count == top_count {
                    break;
                }
            }
            _ if !SEPARATORS.contains(&letter) => is_empty &= letter == '\n' || letter == '\r',
            _ if found.is_none_or(|separator| separator == letter) => found = Some(letter),
            // The wrong choice would give another seal, and nobody would know why.
            _ => {
                return Err(format!(
                    "the {who} have two of `,`, `;` and tab: which one is between the cells? Say it last: `comma`, `semicolon` or `tab`"
                ));
            }
        }
    }
    Ok(found)
}

fn has_cells_below_the_first_line(table: &str) -> bool {
    let table = table.trim_start_matches(['\r', '\n']);
    let mut below = letters_outside_quotes(table).skip_while(|letter| *letter != '\n');
    below.any(|letter| SEPARATORS.contains(&letter))
}

/// A quoted cell gives one quote, whatever is in it.
fn letters_outside_quotes(table: &str) -> impl Iterator<Item = char> + '_ {
    // A quote opens a cell at its start alone: `5" pipe` has one in its text.
    let (mut is_quoted, mut may_open, mut starts_a_row) = (false, true, true);
    table.chars().filter(move |letter| {
        if starts_a_row && *letter == BYTE_ORDER_MARK {
            return true;
        }
        let was_quoted = is_quoted;
        starts_a_row = !was_quoted && *letter == '\n';
        if *letter == '"' && (is_quoted || may_open) {
            is_quoted = !is_quoted;
        }
        // Two quotes in a row are one of the text: the cell goes on.
        may_open = (!was_quoted && (SEPARATORS.contains(letter) || *letter == '\n'))
            || (*letter == '"' && was_quoted);
        !was_quoted
    })
}

/// Most are pieces of the table. One that was between quotes is written anew.
type Cells<'table> = Vec<Cow<'table, str>>;

/// The cells of the first row, then what follows it.
fn next_row(table: &str, separator: Option<char>) -> Result<(Cells<'_>, &str), &'static str> {
    // Most rows have no quote: their cells are taken as they are.
    if let Some((line, after)) = table.split_once('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if !line.contains(['"', '\r']) {
            let cells = separator.map(|separator| line.split(separator).map(Cow::from).collect());
            return Ok((cells.unwrap_or_else(|| vec![line.into()]), after));
        }
    }
    let (mut cells, mut cell) = (Vec::new(), String::new());
    let mut is_quoted = false;
    let mut rest = table;
    let ends_a_cell = |letter: char| matches!(letter, '\r' | '\n') || Some(letter) == separator;
    let ends_a_text = |letter: char| letter == '"' || ends_a_cell(letter);
    loop {
        // Most letters are the text of a cell, and are taken together.
        let text_end = if is_quoted { rest.find(['"', '\n']) } else { rest.find(ends_a_text) };
        let (text, after) = rest.split_at(text_end.unwrap_or(rest.len()));
        cell.push_str(text);
        let Some(letter) = after.chars().next() else { break };
        rest = &after[letter.len_utf8()..];
        match letter {
            '"' if is_quoted && rest.starts_with('"') => {
                cell.push('"'); // two of them are one of the text
                rest = &rest[1..];
            }
            '"' if is_quoted => {
                is_quoted = false;
                if rest.chars().next().is_some_and(|letter| !ends_a_cell(letter)) {
                    return Err(
                        "a cell goes on after the quote that closes it: a quote of the text is written twice",
                    );
                }
            }
            _ if is_quoted => {
                // An end of line in the text: that of Windows is written as the others, and so is that of a file made for Windows twice.
                cell.truncate(cell.trim_end_matches('\r').len());
                cell.push('\n');
            }
            '\r' if rest.starts_with('\n') => {} // the end of a line, on Windows
            '\r' => return Err("its end is that of old Macs: save the table as \"CSV UTF-8\""),
            '"' if cell.is_empty() => is_quoted = true,
            '"' if cell.trim_start_matches(' ').is_empty() => {
                return Err("a quote opens a cell after a space: take the space out");
            }
            '\n' => {
                cells.push(cell.into());
                return Ok((cells, rest));
            }
            _ if Some(letter) == separator => cells.push(std::mem::take(&mut cell).into()),
            _ => cell.push(letter),
        }
    }
    cells.push(cell.into());
    if is_quoted { Err("a quote opens there, and never closes") } else { Ok((cells, "")) }
}

/// Some programs write an accent as a letter of its own, after the one that it goes on. On the screen it is the same text, and nobody would know why
/// the seals differ.
fn composed(cell: Cow<'_, str>) -> Cow<'_, str> {
    if is_nfc(&cell) {
        return cell;
    }
    let mut text = String::with_capacity(cell.len());
    let mut done = 0;
    for (place, ideograph) in cell.match_indices(is_written_otherwise) {
        text.extend(cell[done..place].nfc());
        text.push_str(ideograph);
        done = place + ideograph.len();
    }
    text.extend(cell[done..].nfc());
    text.into()
}

/// The ideographs that Unicode keeps for a name written in another way than the usual one: they are not the same on the screen, and stay as they are.
fn is_written_otherwise(letter: char) -> bool {
    matches!(letter, '\u{f900}'..='\u{faff}' | '\u{2f800}'..='\u{2fa1f}')
}

fn written(cells: &Cells<'_>) -> String {
    let mut text = String::with_capacity(cells.iter().map(|cell| cell.len() + 1).sum());
    for (number, cell) in cells.iter().enumerate() {
        if number > 0 {
            text.push(OUR_SEPARATOR);
        }
        if cell.contains(SEPARATORS) || cell.contains(['"', '\n', '\r']) {
            text.push('"');
            text.push_str(&cell.replace('"', "\"\""));
            text.push('"');
        } else {
            text.push_str(cell);
        }
    }
    text
}
