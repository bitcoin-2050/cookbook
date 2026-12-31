//! Puts the pages, their programs and the samples in the command, so that it works far from the book, and without a network.

use std::error::Error;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher as _};
use std::path::{Path, PathBuf};
use std::{env, fs};

/// The folders that the command does without: what a build leaves, the speeds, the emulators of the chips, and the tests that start several
/// programs at once. `cookbook test` plays those of one program, that are in its file `tests.rs`.
const FOLDERS_LEFT_OUT: [&str; 6] =
    ["target", "speeds", "emulators", "emulator", "renode", "tests"];
const FILES_LEFT_OUT: [&str; 2] = ["Cargo.lock", ".gitignore"];

fn main() -> Result<(), Box<dyn Error>> {
    let command = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let book = command.parent().ok_or("the command is not in the book")?;

    let mut files = vec![];
    for name in ["Cargo.toml", "LICENSE", "NOTICE", "README.md"] {
        files.push(book.join(name));
    }
    for entry in fs::read_dir(book)? {
        let folder = entry?.path();
        let is_a_page = folder.join("Cargo.toml").is_file() && folder.join("README.md").is_file();
        if is_a_page || folder == book.join("sample") {
            println!("cargo::rerun-if-changed={}", folder.display());
            gather(&folder, &mut files)?;
        }
    }
    files.sort();

    let mut table = String::from("&[\n");
    let mut version = DefaultHasher::new();
    for file in files {
        println!("cargo::rerun-if-changed={}", file.display());
        let words = file.strip_prefix(book)?.iter().map(|word| word.to_string_lossy());
        let name = words.collect::<Vec<_>>().join("/");
        writeln!(table, "    ({name:?}, include_bytes!({:?})),", file.display().to_string())?;
        version.write(name.as_bytes());
        version.write(&fs::read(&file)?);
    }
    println!("cargo::rustc-env=COOKBOOK_VERSION={:016x}", version.finish());
    table.push_str("]\n");
    fs::write(Path::new(&env::var("OUT_DIR")?).join("files.rs"), table)?;
    Ok(())
}

fn gather(folder: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if path.is_dir() {
            if !FOLDERS_LEFT_OUT.contains(&name.as_str()) {
                gather(&path, files)?;
            }
        } else if !FILES_LEFT_OUT.contains(&name.as_str()) {
            files.push(path);
        }
    }
    Ok(())
}
