//! `cookbook play` and `cookbook test`: an example is tried before anything of it is in a folder of somebody.

use std::error::Error;
use std::fs;
use std::path::Path;

use crate::book::{Book, Recipe};
use crate::project::write_in_its_folder;
use crate::script::{Script, script_of};
use crate::shell::{names_in, programs_in, reads_the_folder_of};
use crate::stage::{OF_THE_ACCOUNT, Screen, Stage, is_on_this_computer};
use crate::trades::{doors_of, what_is_seen};
use crate::workshop::{Workshop, erase};

/// What the commands of the pages call besides the programs of the book.
const PROGRAMS_OF_THE_SYSTEM: [&str; 6] = ["curl", "zstd", "python3", "xxd", "dd", "sed"];
/// Bitcoin nodes open no such door on Windows, and the crate is not for it.
const PAGE_NOT_FOR_WINDOWS: &str = "ipc";

/// Plays an example in a folder that goes away, and says what to look at.
pub fn play(book: &Book, recipe: &Recipe) -> Result<String, Box<dyn Error>> {
    let script = script_of(book, recipe)?;
    let name = &recipe.name;
    refuse_what_cannot_be_played(recipe, &script)?;

    let workshop = Workshop::open()?;
    let programs = programs_of(book, &script);
    let built = workshop.build(book, &programs)?;
    println!("\n{name}: {}\n{}\n", recipe.title, sentence_of(recipe));
    if let Some(seen) = what_is_seen(&doors_of(book), name) {
        println!("Look at this: {seen}.");
    }
    if !script.time.is_empty() {
        println!("It takes {}.", script.time);
    }
    let folder = workshop.empty_stage()?;
    set_the_stage(book, &script, &folder)?;
    let played = Stage::new(Screen::new(std::io::stdout()), &folder, &built)?.play(&script);
    erase(&folder)?;
    played?;
    Ok(format!(
        "\nThat was in a folder of its own, and it is gone.\n\n    cookbook test {name}    plays its tests, those of what it refuses too\n    \
         cookbook take {name}    makes a project of it, for you to change\n    cookbook show {name}    shows its page"
    ))
}

/// Plays the tests of an example, that are in the book.
pub fn test(book: &Book, recipe: &Recipe) -> Result<String, Box<dyn Error>> {
    refuse_another_system(recipe)?;
    let name = &recipe.name;
    println!(
        "The tests of {name}. The name of each says what it shows: `breaking_` is what must be refused, and is.\n"
    );
    if !Workshop::open()?.test(book, recipe)? {
        return Err(format!(
            "{name}: a test failed, or cargo did not build them. It says which one above"
        )
        .into());
    }
    Ok(format!("{name}: they all pass. `cookbook take {name}` makes a project of it."))
}

fn refuse_what_cannot_be_played(recipe: &Recipe, script: &Script) -> Result<(), String> {
    let name = &recipe.name;
    refuse_another_system(recipe)?;
    if !script.asks.is_empty() {
        return Err(format!(
            "{name} needs {}: `cookbook show {name}` says how to try it, and `cookbook test {name}` plays its tests without",
            script.asks
        ));
    }
    let called = script.acts.iter().flat_map(|act| programs_in(&act.command));
    let mut of_the_system = called.filter(|one| PROGRAMS_OF_THE_SYSTEM.contains(&one.as_str()));
    match of_the_system.find(|program| !is_on_this_computer(program)) {
        Some(lacking) => Err(format!(
            "{name} is played with {lacking}, that is not on this computer: install it first"
        )),
        None => Ok(()),
    }
}

fn refuse_another_system(recipe: &Recipe) -> Result<(), String> {
    if cfg!(windows) && recipe.page == PAGE_NOT_FOR_WINDOWS {
        return Err(format!("{} is for Linux and macOS", recipe.name));
    }
    Ok(())
}

/// The programs of the book that the script calls.
fn programs_of<'book>(book: &'book Book, script: &Script) -> Vec<&'book Recipe> {
    let is_called = |recipe: &&Recipe| {
        script.acts.iter().any(|act| names_in(&act.command).any(|name| name == recipe.name))
    };
    book.recipes.iter().filter(is_called).collect()
}

/// `curl` draws how far it is, and what a server answers is lost among that.
const HOW_CURL_SPEAKS: &str = "silent\nshow-error\n";

/// Puts in the folder what the commands read: the sample, and the files that the book has under a name that they say.
fn set_the_stage(book: &Book, script: &Script, folder: &Path) -> Result<(), Box<dyn Error>> {
    let of_the_account = folder.join(OF_THE_ACCOUNT);
    fs::create_dir(&of_the_account)?;
    fs::write(of_the_account.join(".curlrc"), HOW_CURL_SPEAKS)?;
    for (name, bytes) in files_to_set(book, script) {
        let file = folder.join(name);
        write_in_its_folder(&file, bytes)
            .map_err(|error| format!("{}: {error}", file.display()))?;
    }
    Ok(())
}

pub fn files_to_set(book: &Book, script: &Script) -> Vec<(&'static str, &'static [u8])> {
    let is_read = |name: &str| {
        script
            .acts
            .iter()
            .any(|act| act.command.contains(name) || reads_the_folder_of(&act.command, name))
    };
    book.every_file().filter(|(name, _)| name.starts_with("sample/") || is_read(name)).collect()
}

/// What the drawing of the page says, for whoever does not see it.
fn sentence_of(recipe: &Recipe) -> &str {
    let drawing = format!("]({}/drawing.svg)", recipe.name);
    let before = recipe.section.split(&drawing).next().unwrap_or_default();
    before.rsplit_once("![").map_or("", |(_, sentence)| sentence)
}
