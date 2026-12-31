//! Finds a program of the cookbook, plays it, and makes a project of it.
//!
//! `cookbook trades`: what people do, and `cookbook trade <name>`: the examples for one of them
//! `cookbook play <program>`: plays it in a folder that goes away, and says what to look at
//! `cookbook test <program>`: plays its tests
//! `cookbook find <words>`: the programs for these words
//! `cookbook list`: all of them, by what you have
//! `cookbook show <program>`: its page
//! `cookbook take <program> [folder]`: makes a project of it, that builds at once
//! `cookbook take <program> --board <board> [folder]`: the project of a device, for its board
//! `cookbook add <program>`: the same, for the project where you are to call

use std::error::Error;
use std::fs;
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, ExitCode};

mod board;
mod book;
mod crates;
mod play;
#[cfg(test)]
mod play_tests;
mod project;
mod readme;
mod script;
mod search;
mod shell;
mod sources;
mod stage;
#[cfg(test)]
mod tests;
mod trades;
mod workshop;

use board::firmware_of;
use book::{Book, Recipe};
use crates::{UNDER_THE_AGPL, crates_of};
use project::Project;
use readme::{A_C_COMPILER, ToCallIt};
use sources::sources_of;
use trades::{Door, doors_for, doors_of};

const USAGE: &str = "usage: cookbook find <words>             the programs for what you want to do
       cookbook trades                   what people do, and the examples of each trade
       cookbook trade <name>             the examples of one
       cookbook list                     all the programs, by what you have
       cookbook play <program>           play it here, in a folder that goes away
       cookbook test <program>           play its tests
       cookbook show <program>           its page
       cookbook take <program> [folder]  make a project of it, ready to run
       cookbook take <program> --board <board> [folder]
                                         the program of a device, for its board
       cookbook add <program>            the same, for the project where you are to call it";

/// As many answers as a screen shows without a scroll.
const MOST_ANSWERS: usize = 12;

/// Fewer, for a name that is not in the book: the first ones are near it, or none is.
const MOST_NAMES_NEAR: usize = 4;

fn main() -> ExitCode {
    let words: Vec<String> =
        std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned()).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let answer = answer_to(&words).and_then(|text| {
        // Whoever reads it may stop at the first lines, as `head` does.
        match writeln!(io::stdout().lock(), "{text}") {
            Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error.into()),
            _ => Ok(()),
        }
    });
    match answer {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // In one piece: another program may write in the same terminal. Nobody may be there to read it.
            let _ = io::stderr().write_all(format!("{error}\n").as_bytes());
            ExitCode::FAILURE
        }
    }
}

fn answer_to(words: &[&str]) -> Result<String, Box<dyn Error>> {
    // Wherever it stands: `cookbook take send-file --help` asks for help, and for no folder of this name.
    if words == ["help"] || words.iter().any(|word| ["--help", "-h"].contains(word)) {
        return Ok(USAGE.to_owned());
    }
    let book = Book::open();
    match words {
        ["find", searched @ ..] if !searched.is_empty() => found(&book, &searched.join(" ")),
        ["list"] => Ok(list(&book)),
        ["trades"] => Ok(trades::list_of(&doors_of(&book))),
        ["trade", typed @ ..] if !typed.is_empty() => trade(&doors_of(&book), &typed.join(" ")),
        ["play", name] => play::play(&book, recipe_named(&book, name)?),
        ["test", name] => play::test(&book, recipe_named(&book, name)?),
        ["show", name] => {
            let recipe = recipe_named(&book, name)?;
            Ok(format!("## {}\n{}", recipe.title, recipe.section.trim_end()))
        }
        ["take", name] => take(&book, without_the_slash(name), without_the_slash(name)),
        ["take", name, "--board", board] => take_for_a_board(&book, name, board, name),
        ["take", name, "--board", board, folder] => take_for_a_board(&book, name, board, folder),
        ["take", name, folder] if !folder.starts_with('-') => take(&book, name, folder),
        ["add", name] => add(&book, without_the_slash(name)),
        [verb @ ("add" | "play" | "test" | "show"), names @ ..] if names.len() > 1 => {
            let each = names.iter().map(|name| format!("`cookbook {verb} {name}`"));
            Err(format!("one at a time: {}", each.collect::<Vec<_>>().join(", then ")).into())
        }
        _ => Err(USAGE.into()),
    }
}

/// A shell that completes the name of a folder adds one: `private-line/`.
fn without_the_slash(typed: &str) -> &str {
    typed.trim_end_matches(['/', '\\'])
}

/// The recipe of this name, or what to do when there is none.
fn recipe_named<'book>(book: &'book Book, typed: &str) -> Result<&'book Recipe, String> {
    let name = without_the_slash(typed);
    if let Some(recipe) = book.recipe(name) {
        return Ok(recipe);
    }
    let mut near = search::names_near(book, name);
    if near.is_empty() {
        near = search::search(book, name);
    }
    near.truncate(MOST_NAMES_NEAR);
    Err(match near.first() {
        Some(_) => format!("no program is named {name}. Near it:\n\n{}", lines_of(book, &near)),
        None => format!("no program is named {name}: `cookbook list` shows them all"),
    })
}

/// The examples of a trade, by its name or by a word of it.
fn trade(doors: &[Door], typed: &str) -> Result<String, Box<dyn Error>> {
    match doors_for(doors, typed)[..] {
        [] => Err(format!(
            "no trade is named {typed}. Those that there are:\n\n{}",
            trades::list_of(doors)
        )
        .into()),
        [door] => Ok(trades::page_of(door, doors)),
        ref several => {
            let names: Vec<String> =
                several.iter().map(|door| format!("`cookbook trade {}`", door.name)).collect();
            Ok(format!("{typed} leads to {}: {}", several.len(), names.join(", ")))
        }
    }
}

fn found(book: &Book, searched: &str) -> Result<String, Box<dyn Error>> {
    // Whoever types a name, with a slip or without, wants this one first.
    let mut recipes = search::names_near(book, searched);
    for recipe in search::search(book, searched) {
        if !recipes.contains(&recipe) {
            recipes.push(recipe);
        }
    }
    let doors = doors_of(book);
    let of_a_trade = match doors_for(&doors, searched)[..] {
        [door] => format!("{}: `cookbook trade {}` shows its examples.", door.title, door.name),
        _ => String::new(),
    };
    let Some(best) = recipes.first() else {
        if !of_a_trade.is_empty() {
            return Ok(of_a_trade);
        }
        let advice = if book.does_without(searched) {
            "the book does not have it, and other crates do it well"
        } else {
            "try another word, or `cookbook list`"
        };
        return Err(format!("nothing for \"{searched}\": {advice}").into());
    };
    let more = match recipes.len().saturating_sub(MOST_ANSWERS) {
        0 => String::new(),
        more => format!("\nand {more} more: add a word"),
    };
    let name = &best.name;
    let of_a_trade = if of_a_trade.is_empty() { of_a_trade } else { of_a_trade + "\n" };
    Ok(format!(
        "{}{more}\n\n{of_a_trade}`cookbook play {name}` plays it here, `cookbook take {name}` makes a project of it.",
        lines_of(book, &recipes)
    ))
}

/// A line for each: its name, what it does, and its license when that asks something.
fn lines_of(book: &Book, recipes: &[&Recipe]) -> String {
    let shown = &recipes[..recipes.len().min(MOST_ANSWERS)];
    let width = shown.iter().map(|recipe| recipe.name.len()).max().unwrap_or(0);
    let lines = shown.iter().map(|recipe| {
        let license = if is_under_the_agpl(book, recipe) { "  (AGPL)" } else { "" };
        format!("{:width$}  {}{license}", recipe.name, recipe.title)
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn is_under_the_agpl(book: &Book, recipe: &Recipe) -> bool {
    let sources = sources_of(book, &recipe.main, &recipe.name);
    let crates = crates_of(book, &recipe.page, sources.files.values());
    crates.iter().any(|dependency| UNDER_THE_AGPL.contains(&dependency.name.as_str()))
}

fn list(book: &Book) -> String {
    let width = book.recipes.iter().map(|recipe| recipe.name.len()).max().unwrap_or(0);
    let mut lines = vec![];
    for shelf in book.shelves() {
        lines.push(shelf.clone());
        for recipe in book.recipes.iter().filter(|recipe| recipe.shelf == *shelf) {
            lines.push(format!("  {:width$}  {}", recipe.name, recipe.title));
        }
        lines.push(String::new());
    }
    lines.push("`cookbook find <words>` searches in them.".to_owned());
    lines.join("\n")
}

fn take(book: &Book, name: &str, folder: &str) -> Result<String, Box<dyn Error>> {
    let mut project = Project::of(book, recipe_named(book, name)?);
    if is_in_a_group_of_programs(Path::new(folder)) {
        project.stand_apart();
    }
    project.write_in(Path::new(folder))?;
    Ok(format!(
        "{folder} is a project, that builds as it is:\n\n    cd {}\n    cargo run --release\n\nIts README.md has the commands to try.{}",
        typed(folder),
        what_it_asks(&project)
    ))
}

fn take_for_a_board(
    book: &Book,
    name: &str,
    board: &str,
    folder: &str,
) -> Result<String, Box<dyn Error>> {
    firmware_of(book, recipe_named(book, name)?, board)?.write_in(Path::new(folder))?;
    Ok(format!(
        "{folder} is the project of the device. Plug the board, and:\n\n    cd {}\n    cargo run --release\n\nIts README.md says what to \
         install first, and where your sensors go.",
        typed(folder)
    ))
}

/// Puts the program beside the code of somebody, and in their `Cargo.toml`. What cargo refuses leaves their project as it was.
fn add(book: &Book, name: &str) -> Result<String, Box<dyn Error>> {
    let mut project = Project::of(book, recipe_named(book, name)?);
    project.follow_its_caller();
    let here = std::env::current_dir()?;
    let Some(yours) = here.ancestors().find(|folder| folder.join("Cargo.toml").is_file()) else {
        let advice = format!("`cargo new shop` makes one, and `cookbook take {name}` another");
        return Err(format!("there is no project of Rust here: {advice}").into());
    };
    if !has_table(yours, "[package]") && !has_table(yours, "[workspace]") {
        let place = yours.join("Cargo.toml");
        let words = "has no line `[package]`, and cargo builds nothing without it";
        return Err(format!("{} {words}", place.display()).into());
    }
    if !has_table(yours, "[package]") {
        let advice = "go in the folder of the one that is to call it";
        return Err(format!("{} is a group of programs: {advice}", yours.display()).into());
    }
    if is_named(yours, name) {
        let advice = "cargo cannot have both. Give yours another name in its Cargo.toml";
        return Err(format!("your project is named {name} too, and {advice}").into());
    }
    // Several programs of a group may call it: it is there once, for all of them.
    let group = yours.ancestors().find(|folder| has_table(folder, "[workspace]"));
    let folder = group.unwrap_or(yours).join(name);
    let is_there = folder.exists();
    if is_there && !(is_named(&folder, name) && folder.join("src/lib.rs").is_file()) {
        let advice = format!("give it another name, then `cookbook add {name}` again");
        return Err(format!("{} is yours, and not this program: {advice}", folder.display()).into());
    }

    let manifest = yours.join("Cargo.toml");
    let before = fs::read(&manifest)?;
    if !is_there {
        project.write_in(&folder)?;
    }
    let mut cargo = Command::new("cargo");
    let for_tests: &[&str] = if project.is_for_tests { &["--dev"] } else { &[] };
    cargo.args(["add", "--quiet"]).args(for_tests).arg("--path").arg(&folder).current_dir(yours);
    if !cargo.status().is_ok_and(|status| status.success()) {
        fs::write(&manifest, before)?;
        if !is_there {
            fs::remove_dir_all(&folder)?;
        }
        return Err("cargo did not take it, and says why above. Your project is as it was".into());
    }
    add_the_crates_of_the_caller(&manifest, &project)?;
    let place = folder.display();
    let was_known = is_there && fs::read(&manifest)? == before;
    let done = match (was_known, project.is_for_tests) {
        (true, _) => format!("{name} was there already, in {place}, and nothing has changed."),
        (false, true) => {
            format!("{name} is in {place}, and in your Cargo.toml, for your tests alone.")
        }
        (false, false) => format!("{name} is in {place}, and in your Cargo.toml."),
    };
    let crates = &project.crates_of_the_caller;
    let to_call_it = ToCallIt {
        line: &project.call,
        other_modules: &project.other_modules,
        crates,
        is_for_tests: project.is_for_tests,
    };
    let names: Vec<String> = crates.iter().map(|one| format!("`{}`", one.name)).collect();
    let crates = match names.as_slice() {
        [] => String::new(),
        names => format!("Your Cargo.toml has what that code names too: {}.", names.join(", ")),
    };
    let title = &project.title_of_the_steps;
    let what_to_call = [
        format!(
            "Its README.md shows what to call, under \"{title}\". Run your program with `cargo run --release`: without it, some of this is several \
             times slower."
        ),
        crates,
        to_call_it.what_else_there_is(),
    ]
    .into_iter()
    .filter(|sentence| !sentence.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    Ok(format!(
        "{done} At the top of the file that calls it:\n\n{}\n\n{}{}",
        project.call,
        what_to_call.trim_end(),
        what_it_asks(&project)
    ))
}

/// Writes, beside the line that cargo wrote for the program, those of the crates that the code of its page names. One that is there already
/// stays as it is: its version is the choice of somebody.
fn add_the_crates_of_the_caller(manifest: &Path, project: &Project) -> Result<(), Box<dyn Error>> {
    let text = fs::read_to_string(manifest)?;
    // The tests see what the program has, and theirs.
    let tables: &[&str] = if project.is_for_tests {
        &["dependencies", "dev-dependencies"]
    } else {
        &["dependencies"]
    };
    let is_in = |table: &str, name: &str| {
        let heading = format!("[{table}]");
        let after = text.lines().skip_while(|line| line.trim_end() != heading).skip(1);
        let mut lines = after.take_while(|line| !line.starts_with('['));
        let its_line = |line: &str| {
            line.strip_prefix(name).is_some_and(|rest| rest.starts_with([' ', '=', '.']))
        };
        lines.any(its_line) || text.contains(&format!("\n[{table}.{name}]"))
    };
    let is_there = |name: &str| tables.iter().any(|table| is_in(table, name));
    let crates = project.crates_of_the_caller.iter();
    let lacking: Vec<String> =
        crates.filter(|one| !is_there(&one.name)).map(|one| one.line() + "\n").collect();
    if lacking.is_empty() {
        return Ok(());
    }
    let start = format!("\n{} = ", project.name);
    let Some(place) = text.find(&start) else {
        let lines = lacking.concat();
        return Err(format!(
            "{}: write these lines under [{}]:\n\n{lines}",
            manifest.display(),
            tables[tables.len() - 1]
        )
        .into());
    };
    let (before, after) = text.split_at(place + 1);
    fs::write(manifest, [before, &lacking.concat(), after].concat())?;
    Ok(())
}

/// Whether the project of this folder has this name.
fn is_named(folder: &Path, name: &str) -> bool {
    let manifest = fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
    let of_the_package = manifest.lines().skip_while(|line| line.trim_end() != "[package]").skip(1);
    let mut fields = of_the_package.take_while(|line| !line.starts_with('['));
    fields.any(|line| {
        let field = line.split_once('=').map(|(field, value)| (field.trim(), value.trim()));
        field == Some(("name", &format!("\"{name}\"")))
    })
}

/// A folder as a terminal takes it.
fn typed(folder: &str) -> String {
    let is_plain = |letter: char| letter.is_alphanumeric() || "-_./\\:~".contains(letter);
    if folder.chars().all(is_plain) { folder.to_owned() } else { format!("\"{folder}\"") }
}

/// Cargo builds together the programs under a folder whose `Cargo.toml` has a table `[workspace]`, and refuses one that is not in it.
fn is_in_a_group_of_programs(folder: &Path) -> bool {
    let above = folder.parent().filter(|parent| !parent.as_os_str().is_empty());
    let above = above.unwrap_or(Path::new(".")).canonicalize();
    above.is_ok_and(|above| above.ancestors().any(|folder| has_table(folder, "[workspace]")))
}

fn has_table(folder: &Path, table: &str) -> bool {
    let manifest = fs::read_to_string(folder.join("Cargo.toml"));
    manifest.is_ok_and(|text| text.lines().any(|line| line.trim_end() == table))
}

/// What somebody has to know before they build on it.
fn what_it_asks(project: &Project) -> String {
    let mut asked = vec![String::new()];
    if project.needs_a_c_compiler {
        asked.push(A_C_COMPILER.to_owned());
    }
    let crates = &project.crates_under_the_agpl;
    if !crates.is_empty() {
        let verb = if crates.len() == 1 { "is" } else { "are" };
        let (names, after) =
            (crates.join(" and "), "or uses it over a network, may ask for its source");
        asked.push(format!(
            "{names} {verb} under the GNU AGPL: whoever receives your program, {after}."
        ));
    }
    asked.join("\n\n")
}
