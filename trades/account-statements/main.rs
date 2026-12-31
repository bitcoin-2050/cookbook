//! Keeps a year of an account in a small file, and gives it back letter for letter.
//!
//! `account-statements pack   <table.csv> <file>`
//! `account-statements unpack <file> <table.csv>`
//! `account-statements month  <file> <2027-03>`: the lines of one month, and its totals

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/clock.rs"]
mod clock;
#[cfg(test)]
#[path = "../shared/clock_tests.rs"]
mod clock_tests;
#[path = "../../compact-encoding/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
mod statement;
#[cfg(test)]
mod tests;
use counted::counted;

use new_file::NewFile;
use statement::Statement;

const USAGE: &str = "usage: account-statements pack   <table.csv> <file>
       account-statements unpack <file> <table.csv>
       account-statements month  <file> <2027-03>";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["pack", table, file] => command::say(pack(Path::new(table), Path::new(file))?),
        ["unpack", file, table] => {
            let statement = open(Path::new(file))?;
            write_new(Path::new(table), statement.to_string().as_bytes())?;
            command::say(format!("{table}: {}", counted(statement.lines.len(), "line")))
        }
        ["month", file, month] => {
            let shown = open(Path::new(file))?.month(month);
            command::say(shown.ok_or_else(|| format!("{file}: it has no line of {month}"))?)
        }
        _ => Err(USAGE.into()),
    }
}

/// The small file has its name once it was opened again and gave the same table: you may then remove yours.
fn pack(table: &Path, file: &Path) -> Result<String, String> {
    let named = |why: &str| format!("{}: {why}", table.display());
    let bytes = fs::read(table).map_err(|error| named(&error.to_string()))?;
    let text = str::from_utf8(&bytes).map_err(|_| named("save it as CSV in UTF-8"))?;
    let statement = Statement::read(text).map_err(|why| named(&why))?;
    let packed = statement.pack().map_err(|why| named(&why))?;
    let given_back = Statement::unpack(&packed).map_err(|error| named(&error.to_string()))?;
    if given_back.to_string() != text {
        return Err(named("it would not come back as it is"));
    }
    write_new(file, &packed)?;
    let (lines, before, after) = (statement.lines.len(), bytes.len(), packed.len());
    Ok(format!("{}: {}, {before} bytes in {after}", file.display(), counted(lines, "line")))
}

fn open(file: &Path) -> Result<Statement, String> {
    let named = |why: &str| format!("{}: {why}", file.display());
    let packed = fs::read(file).map_err(|error| named(&error.to_string()))?;
    Statement::unpack(&packed).map_err(|error| named(&error.to_string()))
}

/// Never over a file that is there.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let written = NewFile::create(path).and_then(|mut file| {
        file.write_all(bytes)?;
        file.keep()
    });
    written.map_err(|error| error.to_string())
}
