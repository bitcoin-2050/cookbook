//! A backup for decades: a folder in one compressed file, signed, and checked to its last byte before anything is taken out of it.
//!
//! `safe-backup new-key <secret key> <public key>`, once
//! `safe-backup new-lock <lock>`, once, if a copy goes on the disk of somebody else
//! `safe-backup save <secret key> <folder> <backup.tar.zst> <label> [<lock>]`: the label says what it is, and is signed too
//! `safe-backup check <public key> <backup.tar.zst> [<date>]`: once a year, to know that this copy is still good. With the date of the last
//! backup, an older one in its place is refused
//! `safe-backup restore <public key> <backup.tar.zst> <new folder> [<lock>]`
//! `safe-backup list <public key> <backup.tar.zst> [<lock>]`: what is in it
//! `safe-backup take <public key> <backup.tar.zst> <file or folder in it> <new folder> [<lock>]`: this one alone

extern crate alloc; // for `sealed.rs`, which works without a system too

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::ExitCode;

mod backup;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../zstd/shared/days.rs"]
mod days;
#[path = "../../shrincs/shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod keys;
mod lock;
#[path = "../shared/sealed.rs"]
mod sealed;

use backup::{Date, check, names_in, restore, restore_part, save, shown};
use keys::{make_key, read, read_secret_key};
use lock::LockKey;

const USAGE: &str = "usage: safe-backup new-key <secret key> <public key>
       safe-backup new-lock <lock>
       safe-backup save <secret key> <folder> <backup.tar.zst> <label> [<lock>]
       safe-backup check <public key> <backup.tar.zst> [<date of the last one>]
       safe-backup restore <public key> <backup.tar.zst> <new folder> [<lock>]
       safe-backup list <public key> <backup.tar.zst> [<lock>]
       safe-backup take <public key> <backup.tar.zst> <file or folder in it> <new folder> [<lock>]";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let (verb, words) = arguments.split_first().ok_or(USAGE)?;
    let words: Vec<&Path> = words.iter().map(Path::new).collect();
    match (verb.to_str(), words.as_slice()) {
        (Some("new-key"), &[secret, public]) => {
            make_key(secret, public)?;
            let (secret, public) = (secret.display(), public.display());
            Ok(format!("{secret}: keep it for yourself\n{public}: put a copy beside each backup"))
        }
        (Some("new-lock"), &[lock]) => {
            LockKey::new_file(lock)?;
            let lock = lock.display();
            Ok(format!("{lock}: without it, a locked backup is lost: keep it in two places"))
        }
        (Some("save"), &[secret, folder, backup, label, ref lock @ ..]) => {
            let lock = read_lock(lock)?;
            let secret_key = read_secret_key(secret)?;
            let label = text(label.as_os_str())?;
            let left_out = save(&secret_key, folder, backup, label, lock.as_ref())?;
            let mut lines = vec![format!("{}: signed, and read back", backup.display())];
            for path in left_out {
                let path = path.display();
                lines
                    .push(format!("{path}: not in it: a pipe, a socket or a device holds nothing"));
            }
            Ok(lines.join("\n"))
        }
        (Some("check"), &[public, backup, ref earliest @ ..]) => {
            let earliest = the_last_word(earliest)?.map(|date| Date::read(text(date.as_os_str())?));
            let earliest = earliest.transpose()?; // before an hour of reading
            let checked = check(&read(public)?, backup)?;
            let backup = backup.display();
            if let Some(earliest) = earliest {
                let is_recent = checked.refuse_if_older_than(&earliest);
                is_recent.map_err(|error| format!("{backup}: {error}"))?;
            }
            let locked = if checked.is_locked { ", locked" } else { "" };
            let (label, made_at) = (checked.label, checked.made_at);
            Ok(format!("{backup}: whole{locked}, signed as \"{label}\", made {made_at}"))
        }
        (Some("restore"), &[public, backup, folder, ref lock @ ..]) => {
            let lock = read_lock(lock)?;
            let checked = check(&read(public)?, backup)?;
            let (label, made_at) = (checked.label.clone(), checked.made_at.clone());
            restore(checked, folder, lock.as_ref())?;
            Ok(format!("{}: \"{label}\", as it was on {made_at}", folder.display()))
        }
        (Some("list"), &[public, backup, ref lock @ ..]) => {
            let lock = read_lock(lock)?;
            let checked = check(&read(public)?, backup)?;
            let names = names_in(checked, lock.as_ref());
            let names = names.map_err(|error| format!("{}: {error}", backup.display()))?;
            let names: Vec<String> = names.iter().map(|name| shown(name)).collect();
            Ok(names.join("\n"))
        }
        (Some("take"), &[public, backup, name, folder, ref lock @ ..]) => {
            let lock = read_lock(lock)?;
            let checked = check(&read(public)?, backup)?;
            let (label, made_at) = (checked.label.clone(), checked.made_at.clone());
            restore_part(checked, name, folder, lock.as_ref())?;
            let taken = folder.join(name.strip_prefix(".").unwrap_or(name));
            Ok(format!("{}: from \"{label}\", as it was on {made_at}", taken.display()))
        }
        _ => Err(USAGE.into()),
    }
}

fn read_lock(words: &[&Path]) -> Result<Option<LockKey>, String> {
    the_last_word(words)?.map(LockKey::read).transpose()
}

/// The one that may be left out, at the end of the command.
fn the_last_word<'words>(words: &[&'words Path]) -> Result<Option<&'words Path>, String> {
    match words {
        [] => Ok(None),
        [word] => Ok(Some(word)),
        [_, extra, ..] => Err(format!("{}: this word is one too many", extra.display())),
    }
}

fn text(word: &OsStr) -> Result<&str, String> {
    word.to_str().ok_or_else(|| format!("{}: this is no text", word.display()))
}

#[cfg(test)]
#[path = "../shared/sealed_tests.rs"]
mod sealed_tests;
#[cfg(test)]
#[path = "../shared/session.rs"]
mod session;
#[cfg(test)]
mod tests;
