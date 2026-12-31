//! Tells whether two copies of a table hold the same rows, in any order, and shows those that differ.
//!
//! `compare-tables <one.csv> <other.csv>`: `<` for a row of the first alone, `>` for a row of the second alone. It sorts nothing.
//!
//! For two tables on two machines, `compare-tables new-secret <file>` once, then on each side `compare-tables sum <table.csv> <file>`: the
//! same line for the same rows. When it is not, `compare-tables sums <table.csv> <file>` gives 256 lines, one for each drawer of rows, and
//! `compare-tables rows <table.csv> <file> <drawer>…` the rows of those that differ: nothing else has to travel.
//!
//! With `lines` before any of these, each line is a row, whatever is in it: for a list or a log.

use std::error::Error;
use std::io::{self, BufWriter, IsTerminal, Write};
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod copy;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/lists.rs"]
mod lists;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod rows;
mod secret;
mod tables;
use lists::Printer;
use rows::Form;
use secret::{new_secret, read_secret};
use tables::{Differences, Table, compare, rows_of_drawers, sum_of, sums_by_drawer};

const USAGE: &str = "usage: compare-tables <one.csv> <other.csv> | new-secret <file> | sum <table.csv> <file of the secret> \
                     | sums <table.csv> <file of the secret> | rows <table.csv> <file of the secret> <drawer>…\n\
                     `lines` before any of these: each line is a row, whatever is in it";

fn main() -> ExitCode {
    command::run(answer)
}

/// Ends with 1 when the tables differ, as `diff` does.
fn answer(words: &[&str]) -> Result<ExitCode, Box<dyn Error>> {
    match words {
        ["lines", words @ ..] => answer_about(Form::Lines, words),
        _ => answer_about(Form::Csv, words),
    }
}

fn answer_about(form: Form, words: &[&str]) -> Result<ExitCode, Box<dyn Error>> {
    match words {
        ["new-secret", file] => {
            new_secret(file)?;
            writeln!(
                command::screen(),
                "{file}: give it to the other machine, and to nobody else"
            )?;
            Ok(ExitCode::SUCCESS)
        }
        ["sum", table, secret] => {
            let (printer, table) =
                (Printer::with_secret(&read_secret(secret)?), Table::open(table, form)?);
            let (sum, count) = sum_of(&table, &printer).map_err(|error| error.to_string())?;
            writeln!(command::screen(), "{} {count} {}", sum.in_words(), word_for_rows(form))?;
            Ok(ExitCode::SUCCESS)
        }
        ["sums", table, secret] => {
            let (printer, table) =
                (Printer::with_secret(&read_secret(secret)?), Table::open(table, form)?);
            let sums = sums_by_drawer(&table, &printer).map_err(|error| error.to_string())?;
            let mut output = BufWriter::new(io::stdout().lock());
            for (drawer, (sum, count)) in sums.into_iter().enumerate() {
                writeln!(output, "{drawer} {} {count} {}", sum.in_words(), word_for_rows(form))?;
            }
            output.flush()?;
            Ok(ExitCode::SUCCESS)
        }
        ["rows", table, secret, drawers @ ..] if !drawers.is_empty() => {
            let number = |word: &&str| {
                word.parse::<u8>()
                    .map_err(|_| format!("{word}: a drawer is a number from 0 to 255"))
            };
            let drawers: Vec<u8> = drawers.iter().map(number).collect::<Result<_, _>>()?;
            let (printer, table) =
                (Printer::with_secret(&read_secret(secret)?), Table::open(table, form)?);
            let mut output = BufWriter::new(io::stdout().lock());
            let see = |row: &[u8]| output.write_all(row).and_then(|()| output.write_all(b"\n"));
            rows_of_drawers(&table, &printer, &drawers, see).map_err(|error| error.to_string())?;
            output.flush()?;
            Ok(ExitCode::SUCCESS)
        }
        [what @ ("sum" | "sums"), "lines", _, _] => Err(format!(
            "`lines` comes first: compare-tables lines {what} <list> <file of the secret>"
        )
        .into()),
        // The secret was forgotten: these are no two tables. A table of this name is `./sum`.
        ["new-secret" | "sum" | "sums" | "rows" | "lines", ..] => Err(USAGE.into()),
        [one, other] => show_the_differences(form, one, other),
        _ => Err(USAGE.into()),
    }
}

fn show_the_differences(form: Form, one: &str, other: &str) -> Result<ExitCode, Box<dyn Error>> {
    let (one, other) = (Table::open(one, form)?, Table::open(other, form)?);
    let differences = compare(&one, &other).map_err(|error| error.to_string())?;
    if differences.is_empty() {
        writeln!(command::screen(), "the same {}", word_for_rows(form))?;
        return Ok(ExitCode::SUCCESS);
    }
    // Whoever reads us, `head` for example, may leave before the end: the answer is still no.
    let _ = print(&differences, &mut BufWriter::new(io::stdout().lock()));
    eprintln!("on one side alone: {}", count_of(&differences));
    Ok(ExitCode::FAILURE)
}

/// A row of several lines is shown on as many: whoever counts the lines finds too much.
fn count_of(differences: &Differences) -> u64 {
    differences.values().map(|times| times.unsigned_abs()).sum()
}

/// Two servers that do not read their tables in the same way see it on the screen.
fn word_for_rows(form: Form) -> &'static str {
    match form {
        Form::Csv => "rows",
        Form::Lines => "lines",
    }
}

/// Each row as it is in its table, byte for byte: two rows that are not in UTF-8 would look the same otherwise. A row of several lines has its
/// sign before each.
fn print(differences: &Differences, output: &mut impl Write) -> io::Result<()> {
    // The screen of Windows takes nothing but UTF-8.
    let is_for_text_alone = cfg!(windows) && io::stdout().is_terminal();
    for (row, count) in differences {
        let sign: &[u8] = if *count > 0 { b"< " } else { b"> " };
        let shown = String::from_utf8_lossy(row);
        let row = if is_for_text_alone { shown.as_bytes() } else { row };
        for _ in 0..count.unsigned_abs() {
            for line in row.split(|byte| *byte == b'\n') {
                output.write_all(&[sign, line, b"\n"].concat())?;
            }
        }
    }
    output.flush()
}

#[cfg(test)]
#[path = "../shared/command_tests.rs"]
mod command_tests;
#[cfg(test)]
mod tests;
