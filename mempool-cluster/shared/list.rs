//! Reads a list kept in a spreadsheet and saved as CSV. Under a line of titles, each line has a name, what it brings, what it takes, and
//! the names of those that it needs, with `;` between them.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::order::{MOST, NoOrder, Thing};

/// Written in the third column: this is behind us, and those that need it may start.
const DONE: &str = "done";
/// Between the cells. Where the comma is for decimals, spreadsheets take `;`. Some save a table with tabs.
const SEPARATORS: [char; 3] = [',', ';', '\t'];
/// The digits between two separators, in `1 000 000`.
const THOUSAND_DIGITS: usize = 3;

/// The name of each thing is at the same place as the thing.
#[derive(Default)]
pub struct List {
    pub names: Vec<String>,
    pub things: Vec<Thing>,
    /// Where each one is in the file.
    lines: Vec<usize>,
    /// The name of the file, for whoever has to correct it.
    file: Option<String>,
}

impl List {
    pub fn read(path: &Path) -> Result<Self, String> {
        let named = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let bytes = fs::read(path).map_err(|error| named(&error))?;
        let text = String::from_utf8(bytes).map_err(|_| named(&"save it as CSV in UTF-8"))?;
        let mut list = Self::from_text(&text).map_err(|error| named(&error))?;
        list.file = Some(path.display().to_string());
        Ok(list)
    }

    /// For a machine that nobody watches: a line that is wrong is left out, and told, and all the others serve. What a thing takes may be 0, or left empty:
    /// this machine counts it by itself.
    pub fn read_unwatched(path: &Path) -> Result<(Self, Vec<String>), String> {
        let named = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let bytes = fs::read(path).map_err(|error| named(&error))?;
        let (mut list, troubles) = Self::right_lines_of(&String::from_utf8_lossy(&bytes), 0);
        list.file = Some(path.display().to_string());
        Ok((list, troubles.iter().map(|trouble| named(trouble)).collect()))
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let (list, troubles) = Self::right_lines_of(text, 1);
        troubles.into_iter().next().map_or(Ok(list), Err)
    }

    /// The lines that are right, and what is wrong with each of the others. A thing takes `least` or more.
    fn right_lines_of(text: &str, least: i64) -> (Self, Vec<String>) {
        let mut troubles = Vec::new();
        let mut lines = (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty());
        let Some((_, titles)) = lines.next() else {
            return (Self::default(), vec!["this list is empty".to_owned()]);
        };
        let columns = Columns::of(titles, least).unwrap_or_else(|trouble| {
            troubles.push(trouble);
            Columns { separator: SEPARATORS[0], titles: Default::default(), least }
        });

        let mut list = Self::default();
        // The place of each name, or none for what is done.
        let mut places: HashMap<String, Option<usize>> = HashMap::new();
        let mut needs_of_each = Vec::new();
        for (number, line) in lines {
            match columns.row_of(line, &places) {
                Ok(None) => {}
                Ok(Some(Row { name, amounts: None, .. })) => {
                    places.insert(name, None);
                }
                Ok(Some(Row { name, amounts: Some((brings, takes)), needs })) => {
                    places.insert(name.clone(), Some(list.things.len()));
                    list.names.push(name);
                    list.things.push(Thing { brings, takes, needs: Vec::new() });
                    list.lines.push(number);
                    needs_of_each.push(needs);
                }
                Err(message) => troubles.push(format!("line {number}: {message}")),
            }
        }
        for ((thing, line), needs) in list.things.iter_mut().zip(&list.lines).zip(&needs_of_each) {
            match places_of_needs(needs, &places) {
                Ok(places) => thing.needs = places,
                Err(need) => troubles
                    .push(format!("line {line}: it needs `{need}`, which is not in the list")),
            }
        }
        (list, troubles)
    }

    pub fn names_of(&self, places: &[usize]) -> Vec<&str> {
        places.iter().map(|&place| self.names[place].as_str()).collect()
    }

    /// The refusal of this list, with the file, the line, and the names in the place of the numbers.
    pub fn in_words(&self, error: &NoOrder) -> String {
        let file = self.file.as_ref().map_or_else(String::new, |file| format!("{file}: "));
        let words = error.in_words(|place| format!("`{}`", self.names[place]));
        let line = error.place().map(|place| format!("line {}: ", self.lines[place]));
        format!("{file}{}{words}", line.unwrap_or_default())
    }
}

/// How the lines of a list are written.
struct Columns {
    separator: char,
    /// Those of the two numbers.
    titles: [String; 2],
    /// A thing takes this or more.
    least: i64,
}

/// A line of a list. What is done has no amounts.
struct Row {
    name: String,
    amounts: Option<(i64, i64)>,
    needs: String,
}

impl Columns {
    fn of(titles: &str, least: i64) -> Result<Self, String> {
        let has_four =
            |separator: &char| cells(titles, *separator).is_some_and(|all| all.len() == 4);
        let separator = SEPARATORS.into_iter().find(has_four).unwrap_or(SEPARATORS[0]);
        let titles = cells(titles, separator).ok_or("line 1: a quote is never closed")?;
        let [_, brings_title, takes_title, _] = titles.as_slice() else {
            return Err("line 1: four titles are expected: a name, two numbers, the needs".into());
        };
        if takes_title.parse::<i64>().is_ok() {
            return Err("line 1: titles are expected, and this is a line of the list".into());
        }
        Ok(Self { separator, titles: [brings_title.clone(), takes_title.clone()], least })
    }

    /// `None` for an empty row of the spreadsheet.
    fn row_of(
        &self,
        line: &str,
        places: &HashMap<String, Option<usize>>,
    ) -> Result<Option<Row>, String> {
        let separator = self.separator;
        let cells = cells(line, separator).ok_or("a quote is never closed")?;
        let [name, brings, takes, needs] = cells.as_slice() else {
            let what =
                if separator == ';' { "a name or needs that have" } else { "a name that has" };
            return Err(format!(
                "{} cells, and 4 are expected. Put {what} a {separator} in quotes",
                cells.len()
            ));
        };
        if cells.iter().all(String::is_empty) {
            return Ok(None);
        }
        if name.is_empty() {
            return Err("the name is missing".to_owned());
        }
        if places.contains_key(name) {
            return Err(format!("`{name}` is there twice"));
        }
        // Some spreadsheets write `Done` by themselves.
        let amounts = if takes.eq_ignore_ascii_case(DONE) {
            None
        } else {
            let [brings_title, takes_title] = &self.titles;
            let brings = whole_number(brings, brings_title, 0)?;
            let may_be_empty = self.least == 0;
            let takes = if takes.is_empty() && may_be_empty {
                0
            } else {
                whole_number(takes, takes_title, self.least)?
            };
            Some((brings, takes))
        };
        Ok(Some(Row { name: name.clone(), amounts, needs: needs.clone() }))
    }
}

/// `accounts;catalogue`. A name may have a `;` in it, as `paint; left wing`: the longest name that is in the list is the one that is meant. What is
/// done is no longer waited for. The error is the first need that is not there.
fn places_of_needs<'cell>(
    needs: &'cell str,
    places: &HashMap<String, Option<usize>>,
) -> Result<Vec<usize>, &'cell str> {
    let mut found = Vec::new();
    let mut rest = needs.trim_matches([';', ' ']);
    while !rest.is_empty() {
        let ends = rest.match_indices(';').map(|(end, _)| end).chain([rest.len()]);
        let known = |end: &usize| places.contains_key(rest[..*end].trim());
        let Some(end) = ends.rev().find(known) else {
            return Err(rest.split(';').next().unwrap_or(rest).trim());
        };
        found.extend(places[rest[..end].trim()]);
        rest = rest[end..].trim_start_matches([';', ' ']);
    }
    Ok(found)
}

/// The cells of a line. A cell in quotes may hold the separator, and a quote written twice. `None` when a quote is never closed.
fn cells(line: &str, separator: char) -> Option<Vec<String>> {
    let mut cells = vec![String::new()];
    let mut is_quoted = false;
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        let is_twice = letter == '"' && is_quoted && letters.peek() == Some(&'"');
        if is_twice {
            letters.next();
            cells.last_mut()?.push('"');
        } else if letter == '"' {
            is_quoted = !is_quoted;
        } else if letter == separator && !is_quoted {
            cells.push(String::new());
        } else {
            cells.last_mut()?.push(letter);
        }
    }
    (!is_quoted).then(|| cells.iter().map(|cell| cell.trim().to_owned()).collect())
}

fn whole_number(cell: &str, title: &str, least: i64) -> Result<i64, String> {
    let number = without_spaces(cell).parse().ok();
    number.filter(|number| (least..=MOST).contains(number)).ok_or_else(|| {
        let advice = advice_for(cell);
        format!("`{cell}` in the column `{title}`: a whole number from {least} to {MOST} is expected{advice}")
    })
}

/// Many spreadsheets write `1 000 000`. A number that has its spaces elsewhere is a mistake, and stays as it is.
fn without_spaces(cell: &str) -> String {
    let is_in_thousands =
        cell.split(char::is_whitespace).skip(1).all(|digits| digits.len() == THOUSAND_DIGITS);
    if is_in_thousands { cell.replace(char::is_whitespace, "") } else { cell.to_owned() }
}

/// Nothing for what is no number, or for a number that is too small.
fn advice_for(cell: &str) -> &'static str {
    let digits = without_spaces(cell).replace([',', '.'], "");
    let is_a_number = digits.bytes().all(|byte| byte.is_ascii_digit());
    let parts: Vec<&str> = cell.split([',', '.']).collect();
    match parts.as_slice() {
        _ if !is_a_number || digits.trim_start_matches('0').is_empty() => "",
        [_] => ". Count in a larger unit, days for hours or megabytes for kilobytes",
        [_, after @ ..] if after.iter().all(|digits| digits.len() == THOUSAND_DIGITS) => {
            ". For a thousand, write 1000. For a part of one, count in a smaller unit"
        }
        _ => ". Count in a smaller unit, hours for days or cents for euros",
    }
}
