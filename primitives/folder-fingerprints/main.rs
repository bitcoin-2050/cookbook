//! Notes the fingerprint of every file of a folder, and says later which ones changed, which are gone and which are new.
//!
//! `folder-fingerprints save <folder> <list>`, then `folder-fingerprints check <folder> <list>` as often as you like. The list
//! is the one that `sha256sum` writes.

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/every_processor.rs"]
mod every_processor;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;

#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../shrincs/shared/files.rs"]
mod files;
mod fingerprints;
use counted::counted;
use files::refuse_if_there;
use fingerprints::{
    changes_between, count_of_files, fingerprints_of, is_another_folder, read_list, save,
};

fn main() -> ExitCode {
    command::run(|words| match words {
        ["save", folder, list] => {
            let list = Path::new(list);
            refuse_if_there(list)?; // now, and not after an hour of reading
            save(&fingerprints_of(Path::new(folder), list)?, list)?;
            let count = counted(count_of_files(&read_list(list)?), "file");
            writeln!(command::screen(), "{}: {count}", list.display())?;
            Ok(ExitCode::SUCCESS)
        }
        ["check", folder, list] => check(Path::new(folder), Path::new(list)),
        _ => Err("usage: folder-fingerprints save|check <folder> <list>".into()),
    })
}

/// Ends with 1 when something changed, so that `cron` or your script knows it.
fn check(folder: &Path, list: &Path) -> Result<ExitCode, Box<dyn Error>> {
    let saved = read_list(list)?;
    let found = fingerprints_of(folder, list)?;
    if is_another_folder(&saved, &found) {
        let folder = folder.display();
        return Err(format!("{folder} has no file of this list: is it the right folder?").into());
    }
    let changes = changes_between(&saved, &found);
    if changes.is_empty() {
        writeln!(
            command::screen(),
            "{}, all as they were",
            counted(count_of_files(&saved), "file")
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    for change in &changes {
        // Whoever reads us may leave before the end: the answer is still no.
        if writeln!(command::screen(), "{change}").is_err() {
            return Ok(ExitCode::FAILURE);
        }
    }
    writeln!(command::screen(), "not as in the list: {}", changes.len())?;
    Ok(ExitCode::FAILURE)
}

#[cfg(test)]
#[path = "../shared/every_processor_tests.rs"]
mod every_processor_tests;
#[cfg(test)]
mod tests;
