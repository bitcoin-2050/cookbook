//! Says what a WebAssembly module asks for, before you run it. The recipe is in `module.rs`.
//!
//! `plugin-needs <module.wasm>`. `plugin-needs example <module.wasm>` writes a small module to try.

use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
mod module;

use module::describe;

const NEEDS_NOTHING: &str = "needs nothing";
const USAGE: &str = "usage: plugin-needs <module.wasm> | example <module.wasm>";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["--help" | "-h", ..] => command::say(USAGE),
        ["example", path] => {
            let file = File::create_new(path).map_err(|error| format!("{path}: {error}"))?;
            Ok((&file).write_all(EXAMPLE)?)
        }
        [path] => {
            let module = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
            let lines = describe(&module).map_err(|error| format!("{path}: {error}"))?;
            with_its_needs(lines).into_iter().try_for_each(command::say)
        }
        _ => Err(USAGE.into()),
    }
}

/// Without a word, nobody would know whether the module was read.
fn with_its_needs(mut lines: Vec<String>) -> Vec<String> {
    if !lines.iter().any(|line| line.starts_with("needs ")) {
        lines.insert(0, NEEDS_NOTHING.to_owned());
    }
    lines
}

/// A module that writes to a log and opens files, as a compiler would write it.
const EXAMPLE: &[u8] = b"\0asm\x01\0\0\0\
    \x01\x84\x80\x80\x80\x00\x01\x60\x00\x00\
    \x02\xbd\x80\x80\x80\x00\x03\
    \x03env\x03log\x00\x00\
    \x16wasi_snapshot_preview1\x09path_open\x00\x00\
    \x03env\x06memory\x02\x01\x01\x10\
    \x03\x82\x80\x80\x80\x00\x01\x00\
    \x07\x87\x80\x80\x80\x00\x01\x03run\x00\x02\
    \x0a\x88\x80\x80\x80\x00\x01\x82\x80\x80\x80\x00\x00\x0b";

#[cfg(test)]
mod tests;
