//! Saves a folder, or a database, on a disk that is not yours: compressed, then sealed. `tar` gathers the files.
//!
//! `backup-folder new-keys <home key> <server key>`, once
//! `backup-folder save <server key> <folder> <folder of the backups> <how many to keep> [<name>]`, every night
//! `backup-folder dump <server key> <name> <folder of the backups> <how many to keep> <command>…`: what a command prints
//! `backup-folder restore <home key> <backup> <new folder>`, or `open <home key> <backup> <new file>` for a dump

extern crate alloc;

use std::borrow::Cow;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

mod backup;
#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/days.rs"]
mod days;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/new_file.rs"]
mod new_file;
#[path = "../shared/sealed.rs"]
mod sealed;

use backup::{
    Files, Opened, keep_the_last, name_for_now, new_keys, open, save_files_of, save_output_of,
    series_of,
};
use command::{Outcome, run, say};
use new_file::{NewFile, NewFolder, hold, is_inside, named, remove_abandoned_of, with_ending};

const USAGE: &str = "usage: backup-folder new-keys <home key> <server key>
       backup-folder save <server key> <folder> <folder of the backups> <how many to keep> [<name>]
       backup-folder dump <server key> <name> <folder of the backups> <how many> <command>…
       backup-folder restore <home key> <backup> <new folder>
       backup-folder open <home key> <backup> <new file>";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, home, server] if action == "new-keys" => {
            new_keys(Path::new(home), Path::new(server))?;
            say(format!("{}: opens the backups, keep it at home", Path::new(home).display()));
            say(format!("{}: makes them, leave it on the server", Path::new(server).display()));
            Ok(())
        }
        [action, server, folder, backups, count] if action == "save" => {
            save_folder(Path::new(folder), None, Path::new(server), Path::new(backups), count)
        }
        [action, server, folder, backups, count, name] if action == "save" => {
            let name = Some(name.to_string_lossy());
            save_folder(Path::new(folder), name, Path::new(server), Path::new(backups), count)
        }
        [action, server, name, backups, count, program, rest @ ..] if action == "dump" => {
            let mut dump = Command::new(program);
            dump.args(rest);
            let name = name.to_string_lossy();
            save(&mut dump, &name, &name, Path::new(server), Path::new(backups), count)
        }
        [action, home, backup, folder] if action == "restore" => {
            restore(Path::new(home), Path::new(backup), Path::new(folder))
        }
        [action, home, backup, file] if action == "open" => {
            let (backup, file) = (Path::new(backup), Path::new(file));
            let mut opened = open(backup, Path::new(home))?;
            let mut new = NewFile::create_private(file)?;
            io::copy(&mut opened.content, &mut new).map_err(|error| named(backup, &error))?;
            new.keep()?;
            tell_what_came_back(file, &opened);
            Ok(())
        }
        _ => Err(USAGE.into()),
    })
}

fn save_folder(
    folder: &Path,
    name: Option<Cow<'_, str>>,
    server_key: &Path,
    backups: &Path,
    count: &OsString,
) -> Outcome {
    let folder = fs::canonicalize(folder).map_err(|error| named(folder, &error))?;
    let name = name.or_else(|| folder.file_name().map(OsStr::to_string_lossy));
    let name = name.ok_or("this folder has no name: give one, at the end")?;
    // Each night would hold all those before it, and take twice as much.
    if is_inside(backups, &folder)? {
        let itself = "the backups would hold themselves: put them outside of the folder";
        return Err(format!("{}: {itself}", backups.display()).into());
    }
    let make = |backup: &Path| save_files_of(&folder, server_key, backup);
    save_made_by(make, &name, &folder.to_string_lossy(), server_key, backups, count)
}

/// Saves what a program prints.
fn save(
    program: &mut Command,
    name: &str,
    what: &str,
    server_key: &Path,
    backups: &Path,
    count: &OsString,
) -> Outcome {
    let make = |backup: &Path| {
        let bytes = save_output_of(program, what, server_key, backup)?;
        Ok((bytes, Files::AsTheyWere))
    };
    save_made_by(make, name, what, server_key, backups, count)
}

/// `what` tells this folder, or this database, from another one of the same name.
fn save_made_by(
    make: impl FnOnce(&Path) -> Result<(u64, Files), Box<dyn Error>>,
    name: &str,
    what: &str,
    server_key: &Path,
    backups: &Path,
    count: &OsString,
) -> Outcome {
    let typed = count.to_string_lossy();
    let count = typed.parse().ok().filter(|count| *count > 0);
    // 0 is "no limit" elsewhere: whoever writes it is not to lose the nights before.
    let count = count.ok_or_else(|| format!("{typed}: say how many backups to keep, 1 or more"))?;
    if name.contains(['/', '\\']) {
        return Err(format!("{name}: this is the name of files, and it has no / in it").into());
    }
    // Never made here: when the disk is not there, its place is an ordinary folder of the server.
    if !backups.is_dir() {
        let advice = "no such folder: is the disk there? The first time, make it yourself";
        return Err(format!("{}: {advice}", backups.display()).into());
    }
    let series = series_of(name, what, server_key)?;
    // Last night's may still be on its way: each night would add one more.
    let _alone = hold(&with_ending(server_key, &format!(".{series}.lock")))?;
    // Another server may be writing its own there, and we do not see its lock.
    remove_abandoned_of(&format!("{series}-"), backups)?;
    let backup = name_for_now(&series, backups)?;
    let (bytes, files) = make(&backup)?;
    say(format!("{}: {bytes} bytes", backup.display()));
    for old in keep_the_last(count, &series, &backup)? {
        say(format!("{}: removed", old.display()));
    }
    match files {
        Files::AsTheyWere => Ok(()),
        Files::SomeChanged => Err("the backup is made, but the files that tar names above changed while it read them: these may be cut in it".into()),
    }
}

/// The folder has its name once the whole backup was opened and found good.
fn restore(home_key: &Path, backup: &Path, folder: &Path) -> Outcome {
    let mut opened = open(backup, home_key)?;
    let new = NewFolder::create(folder)?;
    let mut tar = Command::new("tar");
    tar.args(["-xf", "-", "-C"]).arg(new.path()).stdin(Stdio::piped());
    let mut child = tar.spawn().map_err(|error| format!("tar: {error}"))?;
    let mut input = child.stdin.take().ok_or("tar takes nothing")?;
    let copied = io::copy(&mut opened.content, &mut input);
    drop(input); // tar waits for the end
    let status = child.wait()?;
    copied.map_err(|error| named(backup, &error))?;
    if !status.success() {
        return Err(format!("tar failed: {status}").into());
    }
    new.keep()?;
    tell_what_came_back(folder, &opened);
    Ok(())
}

/// Whoever holds the disk may give one backup under the name of another: these words come from inside.
fn tell_what_came_back(place: &Path, Opened { what, made_at, .. }: &Opened) {
    say(format!("{}: {what}, as it was on {made_at}", place.display()));
}

#[cfg(test)]
mod tests;
