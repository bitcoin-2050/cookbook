//! Compresses the files of a web site for a server that you have already: beside `style.css`, it puts `style.css.zst`, and the
//! server sends the small one to the browsers that open zstd.
//!
//! `pack-site <folder>`: run it each time that you publish. The files for Nginx and Apache are beside this one.

use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
mod site;

use command::{for_each, run, say};
use site::{Report, pack_site};

const USAGE: &str = "usage: pack-site <folder of the site>";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        let [folder] = arguments else {
            return Err(USAGE.into());
        };
        let report = pack_site(Path::new(folder))?;
        let Report { files, bytes, sent_bytes, written, removed, notes, errors } = report;
        say(format!("files: {files}, {bytes} bytes, {sent_bytes} once packed"));
        say(format!("written: {written}, removed: {removed}"));
        notes.iter().for_each(say);
        for_each(errors, |error| Err(error.into()))
    })
}

#[cfg(test)]
mod tests;
