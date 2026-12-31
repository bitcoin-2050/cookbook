//! Makes a small file of what changed between two versions, for those who have the older one: a program, a database, a map.
//!
//! `send-update`: two versions, and somebody who holds the site where the updates are
//! `send-update new-keys <secret key> <public key>`, once
//! `send-update make <secret key> <older> <newer> <number> <update>`: the number of the new version, larger each time. And on the other side
//! `send-update apply <public key> <older> <its number> <update> <newer>`

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod demonstration;
#[path = "../shared/held_file.rs"]
mod held_file;
#[path = "../shared/new_file.rs"]
mod new_file;
mod update;

use command::{run, say};
use new_file::{NewFile, named};
use update::{Version, apply, make, new_keys, read_public_key, read_secret_key};

const USAGE: &str = "usage: send-update
       send-update new-keys <secret key> <public key>
       send-update make <secret key> <older> <newer> <number of the newer> <update>
       send-update apply <public key> <older> <number of the older> <update> <newer>";

fn main() -> ExitCode {
    run(USAGE, |arguments| {
        match arguments {
            [] => demonstration::run()?.iter().for_each(say),
            [action, secret, public] if action == "new-keys" => {
                let (secret, public) = (Path::new(secret), Path::new(public));
                new_keys(secret, public)?;
                say(format!("{}: keep it, and a copy elsewhere", secret.display()));
                say(format!("{}: it goes in your program", public.display()));
            }
            [action, key, older, newer, number, update] if action == "make" => {
                let (number, key) = (read_number(number)?, read_secret_key(Path::new(key))?);
                let newer = read(newer)?;
                let made = make(&read(older)?, &Version { number, content: &newer }, &key)?;
                write(update, &made)?;
                let (update, bytes) = (Path::new(update).display(), made.len());
                say(format!("{update}: {bytes} bytes, for version {number}, of {}", newer.len()));
            }
            [action, key, older, number, update, newer] if action == "apply" => {
                let (number, key) = (read_number(number)?, read_public_key(Path::new(key))?);
                let version =
                    apply(&Version { number, content: &read(older)? }, &read(update)?, &key)
                        .map_err(|error| format!("{}: {error}", Path::new(update).display()))?;
                write(newer, &version.content)?;
                let (newer, number) = (Path::new(newer).display(), version.number);
                say(format!("{newer}: version {number}, {} bytes", version.content.len()));
            }
            _ => return Err(USAGE.into()),
        }
        Ok(())
    })
}

fn read_number(word: &OsString) -> Result<u32, String> {
    let number = word.to_str().and_then(|word| word.parse().ok());
    number.ok_or_else(|| format!("{}: the number of a version is 1, 2, 3", word.display()))
}

fn read(path: &OsString) -> io::Result<Vec<u8>> {
    fs::read(path).map_err(|error| named(Path::new(path), &error))
}

/// A program cut in the middle of its own update still starts: the new version has its name once it is whole.
fn write(path: &OsString, content: &[u8]) -> io::Result<()> {
    let mut file = NewFile::create(Path::new(path))?;
    file.write_all(content)?;
    file.keep()
}

#[cfg(test)]
mod tests;
