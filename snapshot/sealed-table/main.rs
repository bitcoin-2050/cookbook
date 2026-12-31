//! Seals a table, and tells later that it is the same one. The recipe is in `sealed.rs`, and `rows.rs` reads the CSV.
//!
//! `sealed-table save <table.csv> <new file>` gives the seal; then `sealed-table open <file> <seal>`. Three things may be said after the new
//! file, in this order: how many lines stay on top, the titles and a heading above them; how many cells name a row, from the first one; and
//! `comma`, `semicolon` or `tab`, what is between the cells.
//! `sealed-table compare <file> <seal> <newer file> <seal>`: the rows that went, and those that came

use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../primitives/shared/every_processor.rs"]
mod every_processor;
#[path = "../../block-files/shared/given_files.rs"]
mod given_files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[cfg(test)]
#[path = "../../primitives/shared/python.rs"]
mod python;
mod rows;
mod sealed;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;

use rows::{Form, NOTHING_BETWEEN, Row, rows_of};
use sealed::{open, save};

const USAGE: &str = "usage: sealed-table save <table.csv> <new file> [lines on top] [cells that name a row] [comma|semicolon|tab|nothing] | open <file> <seal> | compare <file> <seal> <newer file> <seal>";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["save", table, file, said @ ..] if said.len() < 4 => {
            let form = form_in(said)?;
            let text = fs::read(table).map_err(|error| format!("{table}: {error}"))?;
            let rows = rows_of(&text, &form).map_err(|error| format!("{table}, {error}"))?;
            command::say(save(&rows, Path::new(file))?)
        }
        ["open", file, seal] => {
            let mut output = BufWriter::new(io::stdout().lock());
            write_table(&mut output, &open_named(file, seal)?)?;
            Ok(output.flush()?)
        }
        ["compare", older, older_seal, newer, newer_seal] => {
            let (older, newer) = (open_named(older, older_seal)?, open_named(newer, newer_seal)?);
            write_rows("- ", only_in(&older, &newer))?;
            write_rows("+ ", only_in(&newer, &older))
        }
        _ => Err(USAGE.into()),
    }
}

/// How the table is to be read, in the words of whoever knows it.
fn form_in(said: &[&str]) -> Result<Form, String> {
    let mut form = Form::default();
    let mut numbers = said;
    if let Some((last, before)) = said.split_last()
        && let Some(separator) = separator_called(last)
    {
        form.separator = Some(separator);
        numbers = before;
    }
    let mut numbers = numbers.iter();
    if let Some(count) = numbers.next() {
        let count = count.parse().map_err(|_| format!("{count}: give a number of lines"))?;
        form.top_count = Some(count);
    }
    if let Some(count) = numbers.next() {
        form.key_count =
            count.parse().map_err(|_| format!("{count}: give a number of cells, from 1"))?;
    }
    match numbers.next() {
        Some(word) => Err(format!("{word}: say `comma`, `semicolon`, `tab` or `nothing`")),
        None => Ok(form),
    }
}

fn separator_called(name: &str) -> Option<char> {
    match name {
        "comma" => Some(','),
        "semicolon" => Some(';'),
        "tab" => Some('\t'),
        "nothing" => Some(NOTHING_BETWEEN),
        _ => None,
    }
}

fn open_named(file: &str, seal: &str) -> Result<Vec<Row>, String> {
    // On paper, it may be in capitals.
    let typed = seal.trim().to_ascii_lowercase();
    let seal = typed.parse().map_err(|error| format!("{seal}: {error}"))?;
    open(Path::new(file), seal).map_err(|error| format!("{file}: {error}"))
}

/// The rows of one table that the other does not have, or has otherwise.
fn only_in<'one>(one: &'one [Row], other: &[Row]) -> impl Iterator<Item = &'one Row> {
    let other: HashSet<Row> = other.iter().cloned().collect();
    one.iter().filter(move |row| !other.contains(row))
}

/// Every row as long as the longest one: some programs refuse a table where one is shorter.
fn write_table(output: &mut impl Write, rows: &[Row]) -> io::Result<()> {
    let longest = rows.iter().map(|row| row.cell_count).max().unwrap_or_default();
    for row in rows {
        let empty_cells = ",".repeat(longest - row.cell_count);
        writeln!(output, "{}{empty_cells}", String::from_utf8_lossy(&row.text))?;
    }
    Ok(())
}

fn write_rows<'rows>(
    mark: &str,
    rows: impl Iterator<Item = &'rows Row>,
) -> Result<(), Box<dyn Error>> {
    let mut output = BufWriter::new(io::stdout().lock());
    for row in rows {
        output.write_all(&[mark.as_bytes(), &row.text, b"\n"].concat())?;
    }
    Ok(output.flush()?)
}

#[cfg(test)]
mod tests;
