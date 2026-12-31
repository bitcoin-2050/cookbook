//! A register that shows, years later, that files are those of the day when you added them: contracts, photos, results of a laboratory.
//!
//! `sealed-files <register> add <file or folder>…`, then `sealed-files <register> check <seal>`. The files stay where they are.
//! `sealed-files <register> list` shows what it holds, and `replace <file>…` adds the new version of a file that it has already.

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[path = "../shared/calendar.rs"]
mod calendar;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/given_files.rs"]
mod given_files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../consensus/shared/whole_file.rs"]
mod whole_file;
use calendar::minute_of;

mod register;
use register::{Checked, Page, PutApart, Register, Rest, State, check, list};

/// The disk takes as long for one page as for thousands. What a cut may cost is the work since the last time.
const BETWEEN_TWO_WRITES: Duration = Duration::from_secs(10);

/// What to do of a file that the register has, and that is not the same any more.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AnotherVersion {
    /// Somebody changed it: a page for it would hide this among the others.
    IsAFault,
    IsWanted,
}

fn main() -> ExitCode {
    command_line::ended("sealed-files", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        [path, "add", given @ ..] if !given.is_empty() => {
            add_all(Path::new(path), given, AnotherVersion::IsAFault)
        }
        [path, "replace", given @ ..] if !given.is_empty() => {
            add_all(Path::new(path), given, AnotherVersion::IsWanted)
        }
        [path, "check", seal] => check_all(Path::new(path), seal),
        [_, "check"] => Err("which seal? Take the last one that you sent away: without it, whoever wrote the register \
                             again would not be seen. `list` shows them all"
            .into()),
        [path, "list"] => {
            let register = list(Path::new(path))?;
            for page in &register.pages {
                writeln!(command_line::screen(), "{}", line_of_page(page))?;
            }
            whole_to_its_end(register.rest)
        }
        _ => Err("usage: sealed-files <register> add <file or folder>… | replace <file>… | check <seal> | list".into()),
    }
}

fn add_all(
    path: &Path,
    given: &[&str],
    another_version: AnotherVersion,
) -> Result<(), Box<dyn Error>> {
    let mut register = Register::open(path)?;
    if let Some(put_apart) = &register.put_apart {
        tell_of(put_apart);
    }
    let is_a_fault = another_version == AnotherVersion::IsAFault;
    let (mut held, mut left_out, mut last_write) = (0, 0, Instant::now());
    for given in given {
        for file in register.files_in(Path::new(given)) {
            match file.map_err(Into::into).and_then(|file| register.entry_of(file)) {
                Ok(entry) if register.holds(&entry) => held += 1,
                Ok(entry) if is_a_fault && register.holds_another(&entry) => {
                    left_out += 1;
                    eprintln!("CHANGED since the register has it: {}", on_one_line(&entry.file));
                }
                Ok(entry) => register.add(entry, now()?)?,
                Err(error) => {
                    left_out += 1;
                    eprintln!("not in the register: {}", on_one_line(&error.to_string()));
                }
            }
            if last_write.elapsed() > BETWEEN_TWO_WRITES {
                show_new_pages(&mut register)?;
                last_write = Instant::now();
            }
        }
    }
    show_new_pages(&mut register)?;
    if held > 0 {
        eprintln!("in the register already: {held}");
    }
    if left_out > 0 {
        return Err(format!("files that could not be added: {left_out}").into());
    }
    Ok(())
}

fn tell_of(put_apart: &PutApart) {
    let file = put_apart.file.display();
    if put_apart.is_half_a_page {
        eprintln!("the register was cut in the middle of a page: add the last files again");
        eprintln!("what was left of this page is in {file}");
    } else {
        eprintln!("after the last page, there was something that is no page: it is in {file} now");
    }
}

/// In seconds since 1970.
fn now() -> Result<u32, Box<dyn Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs().try_into()?)
}

/// A seal is shown once its page is on the disk for good.
fn show_new_pages(register: &mut Register) -> Result<(), Box<dyn Error>> {
    for page in register.keep()? {
        writeln!(command_line::screen(), "{} {}", page.seal, on_one_line(page.file()))?;
    }
    Ok(())
}

fn check_all(register: &Path, seal: &str) -> Result<(), Box<dyn Error>> {
    let seal = seal.parse().map_err(|error| format!("{seal}: {error}"))?;
    let mut failed = 0;
    let rest = check(register, &seal, |checked| {
        let is_right = matches!(checked.state, State::Unchanged | State::Replaced { .. });
        failed += usize::from(!is_right);
        writeln!(command_line::screen(), "{}", line_of(&checked))
    })?;
    let end = whole_to_its_end(rest);
    if failed == 0 {
        return end;
    }
    let faults = format!("files that changed, or that cannot be read: {failed}");
    // Both are told: what was cut away may be a file that is gone.
    Err(end.map_or_else(|cut| format!("{faults}; {cut}"), |()| faults.clone()).into())
}

/// Whoever reads a register that was cut must hear of it: nothing else says that a page is missing.
fn whole_to_its_end(rest: Rest) -> Result<(), Box<dyn Error>> {
    match rest {
        Rest::Nothing => Ok(()),
        Rest::HalfAPage => {
            Err("the register is cut in the middle of the next page: this copy is not whole".into())
        }
        Rest::SomethingElse => {
            eprintln!(
                "after the last page, there is something that is no page: the next `add` puts it in a file beside"
            );
            Ok(())
        }
    }
}

fn line_of_page(page: &Page) -> String {
    format!("{} {} {}", minute_of(page.time), page.seal, on_one_line(page.file()))
}

fn line_of(checked: &Checked) -> String {
    let Checked { page, state, is_covered } = checked;
    let state = match state {
        State::Unchanged => "unchanged".to_owned(),
        State::Changed => "CHANGED".to_owned(),
        State::Replaced { time } => format!("replaced on {}", minute_of(*time)),
        State::Unreadable(reason) => format!("CANNOT BE READ, {reason}"),
    };
    let after = if *is_covered { "" } else { " (added after this seal)" };
    format!("{} {}: {state}{after}", minute_of(page.time), on_one_line(page.file()))
}

/// The name of a file may hold an end of line, or what turns a line round: shown as it is, it would write a line of its own.
fn on_one_line(file: &str) -> String {
    let is_an_order = |character: char| match character {
        '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => true,
        other => other.is_control(),
    };
    let mut shown = String::new();
    for character in file.chars() {
        if is_an_order(character) {
            shown.extend(character.escape_default());
        } else {
            shown.push(character);
        }
    }
    shown
}

#[cfg(test)]
mod tests;
