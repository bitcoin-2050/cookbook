//! Signs a whole folder with one signature, and says years later which file was changed, removed or added.
//!
//! `signed-folder keygen <secret key> <public key>`: the same keys as those of `sign-files keygen`
//! `signed-folder sign <secret key> <folder> <signed list>`
//! `signed-folder check <public key> <folder> <signed list> [contents]`: with this word, whatever became of the right to run

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../shared/files.rs"]
mod files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/keys.rs"]
mod keys;
mod list;
use counted::{counted, one_or_many};

use keys::{keygen, read_public_key, read_secret_key, structure_of_keys};
use list::{Content, Files, content_of, differences, read_signed, sign};

const USAGE: &str = "usage: signed-folder keygen <secret key> <public key>
       signed-folder sign <secret key> <folder> <signed list>
       signed-folder check <public key> <folder> <signed list> [contents]";

/// The word that leaves the right to run aside.
const CONTENTS: &str = "contents";
const RIGHTS_ALONE: &str = "the files are as signed, and not the right to run them. A USB key gives it to every file: \
                            to leave it aside, add the word `contents`";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    if let [verb, secret, public] = arguments
        && verb == "keygen"
    {
        return keygen(Path::new(secret), Path::new(public));
    }
    let [verb, key, folder, signed, options @ ..] = arguments else { return Err(USAGE.into()) };
    let (key, folder, signed) = (Path::new(key), Path::new(folder), Path::new(signed));
    if verb == "sign" && options.is_empty() {
        refuse_a_list_inside(folder, signed)?;
        let content = sign(&read_secret_key(key, structure_of_keys()?)?, folder, signed)?;
        let (aside, count) = (left_aside(&content), content.files.len());
        Ok(format!("{aside}{}: {} signed", folder.display(), counted(count, "file")))
    } else if verb == "check" && (options.is_empty() || options == [CONTENTS]) {
        let mut files = read_signed(&read_public_key(key)?, signed)?;
        if !options.is_empty() {
            for file in files.values_mut() {
                file.rights = None;
            }
        }
        check(&files, folder)
    } else {
        Err(USAGE.into())
    }
}

fn check(files: &Files, folder: &Path) -> Result<String, Box<dyn Error>> {
    let content = content_of(folder)?;
    let found = differences(files, &content.files);
    let lines = found.contents.iter().chain(&found.rights).map(|line| format!("{line}\n"));
    let told = left_aside(&content) + &lines.collect::<String>();
    let (folder, count) = (folder.display(), files.len());
    if !found.contents.is_empty() {
        return Err(format!("{told}{folder}: this is not what was signed").into());
    }
    if !found.rights.is_empty() {
        return Err(format!("{told}{folder}: {RIGHTS_ALONE}").into());
    }
    let are_known = |files: &Files| files.values().all(|file| file.rights.is_some());
    let is_compared = are_known(files) && are_known(&content.files);
    // Windows has no such right: it is told there of a list that was signed where files have one.
    let is_left_aside = !is_compared && (cfg!(unix) || are_known(files));
    let but = if is_left_aside { ". Nobody looked at the right to run them" } else { "" };
    let as_signed = one_or_many(count, "file, as signed", "files, all as signed");
    Ok(format!("{told}{folder}: {as_signed}{but}"))
}

/// A line for each: somebody could give such a name to a paper, and no signature covers it.
fn left_aside(content: &Content) -> String {
    let lines = content.left_aside.iter();
    lines.map(|name| format!("left aside, as a file of the system: {name}\n")).collect()
}

/// In the folder, the list would be a file that it does not name.
fn refuse_a_list_inside(folder: &Path, signed: &Path) -> Result<(), Box<dyn Error>> {
    let beside = signed.parent().filter(|parent| !parent.as_os_str().is_empty());
    let beside = beside.unwrap_or(Path::new("."));
    let whole = |path: &Path| path.canonicalize().map_err(|error| files::named(path, &error));
    if whole(beside)?.starts_with(whole(folder)?) {
        return Err(
            files::named(signed, &"put the signed list beside the folder, not in it").into()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
