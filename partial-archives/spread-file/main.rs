//! Spreads a file over several places, sealed, each piece in two of them, and gives it back when one is lost, damaged, or in other hands.
//!
//! `spread-file cut <file> <new key> <folder>…`, one new folder on each disk or at each place, with `--copies 3` at the end to have each piece in three
//! of them; `spread-file check <key> <folder>…`; `spread-file restore <new file> <key> <folder>…`, with the folders that are left;
//! `spread-file replace <new folder> <key> <folder>…`, to make again the one that is lost; `spread-file look <folder>…`, for who has no key.

extern crate alloc;

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/sealed.rs"]
mod sealed;
#[cfg(test)]
#[path = "../shared/session.rs"]
mod session;
mod spread;
#[path = "../shared/whole_file.rs"]
mod whole_file;
use counted::counted;

use command_line::{print, warn};
use key_files::read_key;
use spread::{
    Share, USUAL_COPIES, copies_wanted, cut, lists_that_differ, on_one_disk, open_all,
    open_every_copy, replace, restore, still_away,
};

const USAGE: &str = "give cut <file> <new key> <folder>…, with --copies 3 at the end for three copies, or check <key> <folder>…, or restore <new file> <key> <folder>…, or replace <new folder> <key> <folder>…, or look <folder>…";

fn main() -> ExitCode {
    command_line::ended("spread-file", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command_line::arguments()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["cut", file, key_file, folders @ .., "--copies", copies] if are_names(folders) => {
            let copies = copies.parse().map_err(|_| format!("{copies}: not a number of copies"))?;
            cut_and_tell(file, key_file, folders, copies)?;
        }
        ["cut", file, key_file, folders @ ..] if are_names(folders) => {
            cut_and_tell(file, key_file, folders, USUAL_COPIES)?;
        }
        ["check", key_file, folders @ ..] => check(key_file, folders)?,
        ["look", folders @ ..] => look(folders)?,
        ["restore", file, key_file, folders @ ..] => {
            let key = read_key(Path::new(key_file))?;
            let shares = open_all(folders, warn)?;
            let count = restore(Path::new(file), &key, &shares)?;
            print(format_args!("{file}: {}", pieces(count)));
        }
        ["replace", new_folder, key_file, folders @ ..] => {
            let key = read_key(Path::new(key_file))?;
            let shares = open_all(folders, warn)?;
            replace(Path::new(new_folder), &key, &shares)?;
            print(format_args!("{new_folder}: made again, and the key opens all that is in it"));
            match still_away(&shares) {
                0 => {}
                away => warn(format_args!(
                    "folders of this file that are still away: {away}. Make them again too"
                )),
            }
            warn_of_one_disk(&[&[*new_folder], folders].concat());
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// `--copies` alone, or at another place, is no new folder.
fn are_names(words: &[&str]) -> bool {
    !words.iter().any(|word| word.starts_with("--"))
}

fn cut_and_tell(
    file: &str,
    key_file: &str,
    folders: &[&str],
    copies: usize,
) -> Result<(), Box<dyn Error>> {
    let count = cut(Path::new(file), Path::new(key_file), folders, copies)?;
    print(format_args!("{file}: {}, sealed, each in {}", pieces(count), counted(copies, "folder")));
    print(format_args!("{key_file}: it opens them all; without it nobody does, you included"));
    warn_of_one_disk(folders);
    Ok(())
}

/// The key must open every piece in as many folders as on the first day. A folder that is away counts as lost, and one whose list is damaged is on a disk
/// that fails: this is the day when something can still be done.
fn check(key_file: &str, folders: &[&str]) -> Result<(), Box<dyn Error>> {
    let key = read_key(Path::new(key_file))?;
    let mut is_whole = true;
    let mut tell = |fault: String| {
        warn(fault);
        is_whole = false;
    };
    let shares = open_all(folders, &mut tell)?;
    let opened = open_every_copy(&key, &shares)?;
    lists_that_differ(&shares).into_iter().chain(opened.faults).for_each(&mut tell);
    print(format_args!("with {key_file}, {}", summary_of(&opened.copies)));
    warn_of_one_disk(folders);
    if opened.copies.contains(&0) {
        return Err("some pieces are in none of these folders".into());
    }
    if !shares.iter().all(Share::is_finished) {
        return Err("this cut was stopped just before its end: give the same command again".into());
    }
    let wanted = copies_wanted(&shares);
    if is_whole && opened.copies.iter().all(|copies| *copies >= wanted) {
        return Ok(());
    }
    Err("a folder is bad, or away: make it again elsewhere, with spread-file replace, while the others have every piece".into())
}

/// For who keeps a folder of somebody else. That its pieces open, `check` alone says, with the key.
fn look(folders: &[&str]) -> Result<(), Box<dyn Error>> {
    let mut is_whole = true;
    let mut tell = |fault: String| {
        warn(fault);
        is_whole = false;
    };
    for share in open_all(folders, &mut tell)? {
        let name = &share.name;
        match share.kept_and_changed() {
            Some((kept, 0)) => {
                print(format_args!("{name}: {}, as they were written", pieces(kept)));
            }
            Some((kept, changed)) => {
                tell(format!("{name}: pieces that are lost there: {changed} of {kept}"));
            }
            None => {} // told already: its list is damaged
        }
    }
    if is_whole { Ok(()) } else { Err("tell the one who has the key".into()) }
}

/// `15 pieces: in 2 folders 5, in 1 folder 10`: each piece is counted, however many have it.
fn summary_of(copies: &[usize]) -> String {
    let mut pieces_by_copies = BTreeMap::new();
    for count in copies {
        *pieces_by_copies.entry(*count).or_insert(0) += 1;
    }
    let counts: Vec<String> = pieces_by_copies
        .iter()
        .rev()
        .map(|(copies, pieces)| match copies {
            0 => format!("in no folder {pieces}"),
            _ => format!("in {} {pieces}", counted(*copies, "folder")),
        })
        .collect();
    format!("{}: {}", pieces(copies.len()), counts.join(", "))
}

fn pieces(count: usize) -> String {
    counted(count, "piece")
}

fn warn_of_one_disk(folders: &[&str]) {
    if let Some((one, other)) = on_one_disk(folders) {
        warn(format_args!("{one} and {other} are on one disk: it would take both"));
    }
}

#[cfg(test)]
#[path = "../shared/sealed_tests.rs"]
mod sealed_tests;
#[cfg(test)]
mod tests;
