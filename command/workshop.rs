//! The folder where the programs of the book are built. It stays from one call to the next, so that each crate is compiled once.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::error::Error;
use std::fs::{self, File, TryLockError};
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::book::{Book, Recipe};
use crate::project::{Project, write_in_its_folder};
use crate::readme::A_C_COMPILER;

const NAME: &str = "bitcoin2050-cookbook";
/// Another text in the files of the book, another version: what an earlier one left is written again.
const VERSION_OF_THE_BOOK: &str = env!("COOKBOOK_VERSION");

#[cfg(unix)]
const FOR_THIS_ACCOUNT_ALONE: u32 = 0o700;

const PROGRAMS_ALONE: &str = "\
# Made by `cookbook play`: each program that was played is in `programs`, as `cookbook take` gives it.
[workspace]
resolver = \"3\"
members = [\"programs/*\"]
";

pub struct Workshop {
    folder: PathBuf,
    /// Held as long as this one works: two at once would write in the same files.
    _lock: File,
}

/// A program that was built, and where it is.
pub type Built = BTreeMap<String, PathBuf>;

/// A folder for this account alone, with those above it that are not there yet. Whoever may write in one of them puts a program of their own in the
/// place of the one that waits for calls below, and such a program refuses to start.
fn make_private(folder: &Path) -> std::io::Result<()> {
    let mut private = fs::DirBuilder::new();
    private.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut private, FOR_THIS_ACCOUNT_ALONE);
    private.create(folder)?;
    // It may be there already, as an earlier version made it.
    #[cfg(unix)]
    fs::set_permissions(
        folder,
        std::os::unix::fs::PermissionsExt::from_mode(FOR_THIS_ACCOUNT_ALONE),
    )?;
    Ok(())
}

impl Workshop {
    pub fn open() -> Result<Self, Box<dyn Error>> {
        Self::open_in(&place_for_what_can_be_made_again()?.join(NAME))
    }

    pub fn open_in(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let told = |error: std::io::Error| format!("{}: {error}", folder.display());
        make_private(folder).map_err(told)?;
        let lock = File::create(folder.join("one-at-a-time")).map_err(told)?;
        if let Err(TryLockError::WouldBlock) = lock.try_lock() {
            eprintln!(
                "Another `cookbook` plays or tests at this moment: this one starts after it."
            );
            lock.lock().map_err(told)?;
        }
        let workshop = Self { folder: folder.to_owned(), _lock: lock };
        workshop.forget_another_version().map_err(told)?;
        Ok(workshop)
    }

    /// An empty folder for the files of one play, for this account alone. What a play that was cut had left goes first.
    pub fn empty_stage(&self) -> Result<PathBuf, Box<dyn Error>> {
        let stage = self.folder.join("stage");
        erase(&stage)?;
        make_private(&stage).map_err(|error| format!("{}: {error}", stage.display()))?;
        Ok(stage)
    }

    /// Builds the programs as projects of their own: each takes its own crates, and nothing for the rest of its page.
    pub fn build(&self, book: &Book, recipes: &[&Recipe]) -> Result<Built, Box<dyn Error>> {
        let programs = self.folder.join("programs");
        let is_new = recipes.iter().any(|recipe| !programs.join(&recipe.name).exists());
        if is_new {
            println!(
                "It is built first: a minute, most often less. What is built stays in {},",
                self.folder.display()
            );
            println!("and the next ones take less. Erase this folder when you like.\n");
        }
        let mut needs_a_c_compiler = false;
        for recipe in recipes {
            let mut project = Project::of(book, recipe);
            project.follow_its_caller();
            needs_a_c_compiler |= project.needs_a_c_compiler;
            let folder = programs.join(&recipe.name);
            for (name, bytes) in &project.files {
                write_when_it_changed(&folder.join(name), bytes)?;
            }
        }
        write_when_it_changed(&self.folder.join("Cargo.toml"), PROGRAMS_ALONE.as_bytes())?;

        let mut cargo = self.cargo("build", &self.folder);
        cargo.arg("--message-format=json-render-diagnostics").stdout(Stdio::piped());
        for recipe in recipes {
            cargo.args(["--package", &recipe.name]);
        }
        if !is_new {
            cargo.arg("--quiet");
        }
        let mut cargo = cargo.spawn().map_err(|error| no_cargo(&error))?;
        let mut built = Built::new();
        if let Some(said) = cargo.stdout.take() {
            for line in BufReader::new(said).lines() {
                let place = executable_in(&line?);
                built.extend(place.and_then(|place| Some((name_of(&place)?, place))));
            }
        }
        if !cargo.wait()?.success() {
            let c_compiler =
                if needs_a_c_compiler { ["\n\n", A_C_COMPILER].concat() } else { String::new() };
            return Err(format!("cargo did not build it, and says why above.{c_compiler}").into());
        }
        Ok(built)
    }

    /// Plays the tests of a program, where they find what they need: in the book.
    pub fn test(&self, book: &Book, recipe: &Recipe) -> Result<bool, Box<dyn Error>> {
        let its_book = self.folder.join("book");
        for (name, bytes) in book.every_file() {
            let bytes =
                if name == "Cargo.toml" { pages_of(book).into_bytes() } else { bytes.to_vec() };
            write_when_it_changed(&its_book.join(name), &bytes)?;
        }
        let mut cargo = self.cargo("test", &its_book);
        cargo.args(["--package", &format!("cookbook-{}", recipe.page), "--bin", &recipe.name]);
        Ok(cargo.status().map_err(|error| no_cargo(&error))?.success())
    }

    fn cargo(&self, subcommand: &str, folder: &Path) -> Command {
        let mut cargo = Command::new("cargo");
        cargo.args([subcommand, "--release", "--target-dir"]).arg(self.folder.join("target"));
        cargo.current_dir(folder).stdin(Stdio::null());
        cargo
    }

    fn forget_another_version(&self) -> std::io::Result<()> {
        let version = self.folder.join("version");
        if fs::read_to_string(&version).is_ok_and(|version| version == VERSION_OF_THE_BOOK) {
            return Ok(());
        }
        for made in ["programs", "book"] {
            erase(&self.folder.join(made))?;
        }
        fs::write(version, VERSION_OF_THE_BOOK)
    }
}

/// Where each system keeps what a program can make again.
fn place_for_what_can_be_made_again() -> Result<PathBuf, String> {
    let folder =
        |name: &str| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    if let Some(chosen) = folder("XDG_CACHE_HOME") {
        return Ok(chosen);
    }
    let of_the_system = if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else {
        let below = if cfg!(target_os = "macos") { "Library/Caches" } else { ".cache" };
        folder("HOME").map(|home| home.join(below))
    };
    let advice = "say where the programs are built, in the variable XDG_CACHE_HOME";
    of_the_system.ok_or_else(|| format!("this account has no folder of its own: {advice}"))
}

fn no_cargo(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        return "cargo is not on this computer: https://rustup.rs installs it, with Rust"
            .to_owned();
    }
    format!("cargo: {error}")
}

/// Cargo compiles again what was written since: a file that has not changed is not touched.
fn write_when_it_changed(file: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(file).is_ok_and(|there| there == bytes) {
        return Ok(());
    }
    write_in_its_folder(file, bytes).map_err(|error| format!("{}: {error}", file.display()))
}

pub fn erase(folder: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The program that a line of cargo names, `"executable":"…"`. A `\` is written twice there.
fn executable_in(line: &str) -> Option<PathBuf> {
    let (_, after) = line.split_once("\"executable\":\"")?;
    let (place, _) = after.split_once('"')?;
    Some(PathBuf::from(place.replace("\\\\", "\\")))
}

fn name_of(program: &Path) -> Option<String> {
    Some(program.file_stem()?.to_string_lossy().into_owned())
}

/// The `Cargo.toml` of the book, with its pages alone: the command itself is not in what it holds.
pub fn pages_of(book: &Book) -> String {
    let manifest = book.text("Cargo.toml");
    let pages: BTreeSet<&str> = book.recipes.iter().map(|recipe| recipe.page.as_str()).collect();
    let pages: Vec<String> = pages.into_iter().map(|page| format!("\"{page}\"")).collect();
    let Some((before, rest)) = manifest.split_once("members = [") else { return manifest };
    let after = rest.split_once(']').map_or("", |(_, after)| after);
    format!("{before}members = [{}]{after}", pages.join(", "))
}
