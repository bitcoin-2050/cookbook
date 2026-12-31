//! Finds an hour in the log of a year, without opening the rest of the file.
//!
//! `hour-of-a-log pack <access.log> <access.log.zst>`, then `hour-of-a-log show <access.log.zst> <from> <to>`. Each line starts
//! with its time, as `2026-12-26T14:05:09Z …`.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/held_file.rs"]
mod held_file;
mod hours;
#[path = "../shared/new_file.rs"]
mod new_file;
use counted::counted;

use command::{Outcome, if_damaged, is_reader_gone, output, run, say, tell};
use hours::{Packed, PackedLog, pack};
use new_file::{NewFile, named};

const USAGE: &str = "usage: hour-of-a-log pack <log> <packed> | show <packed> <from> <to>";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, log, packed] if action == "pack" => {
            let (log, packed) = (Path::new(log), Path::new(packed));
            let Packed { lines, ahead } = pack_file(log, packed)?;
            say(format!("{}: {}", packed.display(), counted(lines, "line")));
            if let [(number, time), others @ ..] = ahead.as_slice() {
                let others = match others.len() {
                    0 => String::new(),
                    count => format!(", and so do others: {count}"),
                };
                let place = format!("{}: line {number}", log.display());
                tell(format!("{place} says {time}, and those after it are of an earlier time"));
                tell(format!("it goes with the line before it{others}"));
            }
            Ok(())
        }
        [action, packed, from, to] if action == "show" => {
            show(Path::new(packed), from.as_encoded_bytes(), to.as_encoded_bytes())
        }
        _ => Err(USAGE.into()),
    })
}

fn pack_file(log: &Path, packed: &Path) -> io::Result<Packed> {
    let in_log = |error: io::Error| named(log, &error);
    let source = File::open(log).map_err(in_log)?;
    let original = source.metadata()?;
    let file = BufWriter::new(NewFile::create_like(packed, &original)?);
    let (file, summary) = pack(BufReader::new(source), file).map_err(in_log)?;
    file.into_inner().map_err(|error| named(packed, error.error()))?.keep()?;
    Ok(summary)
}

fn show(packed: &Path, from: &[u8], to: &[u8]) -> Outcome {
    let in_packed = |error: io::Error| named(packed, &if_damaged(error));
    let mut log = PackedLog::open(File::open(packed).map_err(in_packed)?).map_err(in_packed)?;
    let mut output = output();
    match log.lines_between(from, to, |line| output.write_all(line)) {
        Err(error) if !is_reader_gone(&error) => return Err(in_packed(error).into()),
        outcome => outcome?,
    }
    output.flush()?;
    tell(format!("parts opened: {} out of {}", log.opened_count(), log.part_count()));
    Ok(())
}

#[cfg(test)]
mod tests;
