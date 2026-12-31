//! Finds which files of a folder hold some words, without opening the files. The recipe is in `index.rs`.
//!
//! `search-files index <folder> <index>`, once, and again when the files change; then `search-files find <index> <word>…`. Like `grep`, it
//! ends with the code 1 when it finds nothing. `search-files passed-over <index>` names the files that were not read.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/counted.rs"]
mod counted;
#[path = "../../block-files/shared/given_files.rs"]
mod given_files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod index;
mod letters;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;

use counted::counted;
use index::{Found, Index, save, words_of};

const USAGE: &str =
    "usage: search-files index <folder> <index> | find <index> <word>… | passed-over <index>";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["--help" | "-h", ..] => command::say(USAGE),
        ["index", folder, index] => {
            let words =
                words_of(Path::new(folder)).map_err(|error| format!("{folder}: {error}"))?;
            if words.files.is_empty() {
                // A disk that is not there, for example: the index of before is worth more.
                return Err(
                    format!("{folder}: there is no text in it, and no index was made").into()
                );
            }
            let packed = words.pack().map_err(|error| format!("{folder}: {error}"))?;
            save(Path::new(index), &packed)?;
            for file in &words.unreadable {
                eprintln!("passed over: {file}");
            }
            // One line, and not two thousand for a site full of pictures.
            if let Some(first) = words.not_text.first() {
                let count = words.not_text.len();
                eprintln!("passed over: {count} that are not text, such as {first}");
            }
            let files = counted(words.files.len() as u64, "file");
            let words = counted(words.places.len() as u64, "word");
            command::say(format!("{files}, {words}"))
        }
        ["find", path, words @ ..] if !words.is_empty() => find_in(&open(path)?, path, words),
        ["passed-over", path] => {
            let passed_over = open(path)?.passed_over()?;
            passed_over.into_iter().try_for_each(command::say)
        }
        _ => Err(USAGE.into()),
    }
}

fn open(path: &str) -> Result<Index, String> {
    let packed = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    Index::open(&packed).map_err(|error| format!("{path}: {error}"))
}

fn find_in(index: &Index, path: &str, words: &[&str]) -> Result<(), Box<dyn Error>> {
    // "No file has it" would be false of a file that nobody opened.
    let passed_over = index.passed_over()?.len();
    if passed_over > 0 {
        let files = counted(passed_over as u64, "file");
        eprintln!("not searched: {files}, that `search-files passed-over {path}` names");
    }
    match index.find(words).map_err(|error| format!("{path}: {error}"))? {
        Found::Files(files) if files.is_empty() => {
            Err("each word is in some file, and no file has them all".into())
        }
        Found::Files(files) => files.into_iter().try_for_each(command::say),
        Found::Nowhere(missing) => {
            Err(format!("no file that was read has: {}", missing.join(", ")).into())
        }
    }
}

#[cfg(test)]
mod tests;
