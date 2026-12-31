//! The page of a program, in a project of its own: what is done already is said so, and its links go to what is there.

use std::collections::BTreeMap;

use crate::book::{Book, Recipe, place_of, sections_of};
use crate::crates::Dependency;
use crate::shell::programs_in;
use crate::sources::joined;

/// What a project says when one of its crates has a part in C.
pub const A_C_COMPILER: &str = "It needs a C compiler too: `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on \
                                a Mac, the Build Tools of Visual Studio on Windows.";

/// Every device of the book has a firmware for this one.
pub const BOARD_OF_ALL: &str = "nrf52840";

/// How a page adds what serves its reader in their tests, and is no part of their program.
pub const ADDED_FOR_TESTS: &str = "cargo add --dev";

/// How a page brings a program of the book.
const FROM_THE_BOOK: &str = "cargo install --git";
/// The reader has taken that program too, or this one: cargo ends with an error, and all is well.
const THERE_ALREADY: &str = "Further down, cargo may answer that a program `already exists in destination`: you have it, go on.";

pub const BOOK_ONLINE: &str = "https://github.com/bitcoin-2050/cookbook";

pub fn commands_of(section: &str) -> String {
    section.split("```").skip(1).step_by(2).collect()
}

/// Where the links of a text go, those of the web left out.
pub fn links_of(text: &str) -> impl Iterator<Item = &str> {
    let targets = text.split("](").skip(1).filter_map(|rest| rest.split_once(')'));
    targets.map(|(target, _)| target).filter(|target| !target.contains("://"))
}

/// What the page of a program says of this command, before the steps to do by hand.
pub fn line_of_the_page(book: &Book, recipe: &Recipe) -> String {
    let name = &recipe.name;
    let for_a_board = if book.boards_of(recipe).is_empty() {
        String::new()
    } else {
        format!(
            " For the board, `cookbook take {name} --board {BOARD_OF_ALL}` makes a project of its own."
        )
    };
    format!(
        "**In one command:** [`cookbook add {name}`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there.{for_a_board} Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:"
    )
}

/// What another program writes at the top of its file.
pub struct ToCallIt<'project> {
    pub line: &'project str,
    pub other_modules: &'project [String],
    /// The crates that the code of the page names.
    pub crates: &'project [Dependency],
    pub is_for_tests: bool,
}

impl ToCallIt<'_> {
    pub fn cargo_add(&self) -> &'static str {
        if self.is_for_tests { ADDED_FOR_TESTS } else { "cargo add" }
    }

    /// Nothing, or the commands for the crates that the code names: a program does not see those of its library.
    fn crates_to_add(&self) -> String {
        if self.crates.is_empty() {
            return String::new();
        }
        let add = self.cargo_add();
        let commands = self.crates.iter().map(|one| format!("{add} {}", one.for_cargo_add()));
        format!(
            "\n\nThe code below names these too. `cookbook add` puts them in your `Cargo.toml`, and by hand:\n\n```sh\n{}\n```",
            commands.collect::<Vec<_>>().join("\n")
        )
    }

    /// Nothing, or a sentence that names what the line leaves out.
    pub fn what_else_there_is(&self) -> String {
        let names: Vec<String> =
            self.other_modules.iter().map(|name| format!("`{name}`")).collect();
        match names.as_slice() {
            [] => String::new(),
            [name] => format!("It has {name} too: add it when your code names something of it."),
            [first @ .., last] => format!(
                "It has {} and {last} too: add those that your code names something of.",
                first.join(", ")
            ),
        }
    }
}

/// The section of the program in its page, with what changes in a project of its own.
pub fn readme_of(
    book: &Book,
    recipe: &Recipe,
    places: &BTreeMap<String, String>,
    to_call_it: &ToCallIt<'_>,
    needs_a_c_compiler: bool,
) -> String {
    let (name, page) = (&recipe.name, &recipe.page);
    let (call, what_else_there_is) = (to_call_it.line, to_call_it.what_else_there_is());
    let (add, crates_to_add) = (to_call_it.cargo_add(), to_call_it.crates_to_add());
    let mut to_call_it = format!(
        "The crates and the files are here already: skip the steps that add them. From another project of yours, `{add} --path` \
         with this folder: there, this line takes the place of the `mod` lines.\n\n```rust\n{call}\n```"
    );
    if !what_else_there_is.is_empty() {
        to_call_it.push_str(&["\n\n", &what_else_there_is].concat());
    }
    to_call_it.push_str(&crates_to_add);
    let mut parts = vec![
        format!("# {name}"),
        format!(
            "From the [Bitcoin 2050 cookbook]({BOOK_ONLINE}/blob/main/{page}/README.md), by `cookbook take {name}`. The crates are in \
             `Cargo.toml`, and the files in `src`: nothing is left to add or to copy. \
             Its tests stay [in the book]({BOOK_ONLINE}/blob/main/{page}/{name}/tests.rs), that has what they play with: `cookbook test {name}` plays them."
        ),
    ];
    if needs_a_c_compiler {
        parts.push(A_C_COMPILER.to_owned());
    }
    parts.push(format!("This puts `{name}` among your programs, for the commands below:"));
    // Yours takes the place of the one of the book, or of the one that you had before you changed it.
    parts.push("```sh\ncargo install --force --path .\n```".to_owned());
    let section = section_of(book, recipe, places, &to_call_it);
    let others = other_programs_of(book, recipe);
    if !others.is_empty() || section.contains(FROM_THE_BOOK) {
        parts.push(THERE_ALREADY.to_owned());
    }
    for (its_page, other) in others {
        let install = format!("{FROM_THE_BOOK} {BOOK_ONLINE} cookbook-{its_page} --bin {other}");
        parts.push(format!("The commands call `{other}` too, another program of the book:"));
        parts.push(format!("```sh\n{install}\n```"));
    }

    if !section.contains(&to_call_it) {
        parts.push(to_call_it);
    }
    parts.push(section);
    parts.join("\n\n") + "\n"
}

/// The section of a program in its page. `done` says what is in the project already, in the place of what the page says of this command.
pub fn section_of(
    book: &Book,
    recipe: &Recipe,
    places: &BTreeMap<String, String>,
    done: &str,
) -> String {
    let section = recipe.section.replace(&line_of_the_page(book, recipe), done);
    let mut section = with_links_of_the_project(&section, &recipe.page, places);
    for (in_the_book, place) in places {
        section = section.replace(in_the_book, place);
    }
    let section =
        with_folders_of_the_project(&section, &format!("{}/{}/", recipe.page, recipe.name));
    format!("## {}\n\n{}", recipe.title, section.trim())
}

/// A command that reads a whole folder of the recipe finds it in the project: `sample/catalogue`.
fn with_folders_of_the_project(section: &str, folder_of_the_recipe: &str) -> String {
    let mut in_commands = false;
    let lines = section.lines().map(|line| {
        if line.starts_with("```") {
            in_commands = line == "```sh";
        }
        if in_commands { line.replace(folder_of_the_recipe, "") } else { line.to_owned() }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The other programs of the book that the commands of a page start: the page, and the program.
fn other_programs_of(book: &Book, recipe: &Recipe) -> Vec<(String, String)> {
    let commands = commands_of(&recipe.section);
    let mut started: Vec<String> = commands
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect();
    // One line may start several: `mkdir logs && pack-old-logs logs 0`.
    let blocks = recipe.section.split("```sh\n").skip(1);
    let blocks = blocks.filter_map(|block| block.split("```").next());
    started.extend(blocks.flat_map(programs_in));
    let is_started = |name: &str| name != recipe.name && started.iter().any(|word| word == name);
    let others = book.recipes.iter().filter(|other| is_started(&other.name));
    others.map(|other| (other.page.clone(), other.name.clone())).collect()
}

/// A link to a file of the project goes there, and any other goes to the book.
fn with_links_of_the_project(
    section: &str,
    page: &str,
    places: &BTreeMap<String, String>,
) -> String {
    let headings = headings_of(section);
    let mut parts = section.split("](");
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        text.push_str("](");
        let Some((target, rest)) = part.split_once(')') else {
            text.push_str(part);
            continue;
        };
        text.push_str(&target_in_a_project(target, page, places, &headings));
        text.push(')');
        text.push_str(rest);
    }
    text
}

fn target_in_a_project(
    target: &str,
    page: &str,
    places: &BTreeMap<String, String>,
    headings: &[String],
) -> String {
    let its_page = format!("{BOOK_ONLINE}/blob/main/{page}/README.md");
    if target.contains("://") {
        return target.to_owned();
    }
    if let Some(heading) = target.strip_prefix('#') {
        let is_here = headings.iter().any(|here| here == heading);
        return if is_here { target.to_owned() } else { format!("{its_page}{target}") };
    }
    let (file, heading) = match target.split_once('#') {
        Some((file, heading)) => (file, format!("#{heading}")),
        None => (target, String::new()),
    };
    let name = joined(page, file);
    match places.get(&name) {
        Some(place) => format!("{place}{heading}"),
        None => format!("{BOOK_ONLINE}/blob/main/{name}{heading}"),
    }
}

/// Most pages say "In your project", and some have a better word for it: it is the heading above the line of this command, or else above the copy of a file.
pub fn title_of_the_steps<'page>(section: &'page str, name: &str) -> Option<&'page str> {
    let title_above = |said: &str| {
        let mut title = None;
        let mut is_code = false;
        for line in section.lines() {
            is_code ^= line.starts_with("```");
            if line.contains(said) {
                return title;
            }
            let heading = line.trim_start_matches('#');
            if !is_code && heading != line {
                title = Some(heading.trim());
            }
        }
        None
    };
    title_above(&format!("cookbook add {name}`")).or_else(|| title_above(".rs]("))
}

/// The headings of a section, as a link names them: `### In your project` is `in-your-project`.
fn headings_of(section: &str) -> Vec<String> {
    let below: String = section
        .lines()
        .fold(String::new(), |text, line| text + line.strip_prefix("#").unwrap_or(line) + "\n");
    let titles = sections_of(&below).into_iter().map(|(title, _)| title);
    titles.map(|title| place_of(&title)).collect()
}
