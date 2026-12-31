//! Finds the files that are there several times under other names, and what they waste. It removes nothing.
//!
//! `find-duplicates <folder>`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod duplicates;
#[path = "../shared/every_processor.rs"]
mod every_processor;
use duplicates::{Copies, duplicates_in};

fn main() -> ExitCode {
    command::run(|words| {
        let [folder] = words else {
            return Err("usage: find-duplicates <folder>".into());
        };
        let mut is_complete = true;
        let found = duplicates_in(Path::new(folder), |path, error| {
            is_complete = false;
            let _ = writeln!(io::stderr(), "{}: {error}", path.display());
        })?;
        print(&found, &mut command::screen())?;
        Ok(if is_complete { ExitCode::SUCCESS } else { ExitCode::FAILURE })
    })
}

fn print(found: &[Copies], output: &mut impl Write) -> io::Result<()> {
    for copies in found {
        writeln!(output, "{} bytes, {} times", copies.size_bytes, copies.paths.len())?;
        for path in &copies.paths {
            writeln!(output, "    {}", path.display())?;
        }
    }
    let wasted_bytes: u64 = found.iter().map(Copies::wasted_bytes).sum();
    writeln!(output, "{wasted_bytes} bytes to get back")
}

#[cfg(test)]
#[path = "../shared/command_tests.rs"]
mod command_tests;
#[cfg(test)]
mod tests;
