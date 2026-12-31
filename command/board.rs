//! Makes the project of a device: the program that a board runs, in place of the one that a computer runs.

use crate::book::{BOARDS, Book, Recipe};
use crate::project::{Project, files_of, held_by_the_code};
use crate::readme::{BOOK_ONLINE, section_of};
use crate::sources::{is_called, sources_for_a_chip, without_comments};

const STEPS_FOR_A_BOARD: &str = "README.md#put-one-on-your-board";

pub fn firmware_of(book: &Book, recipe: &Recipe, board: &str) -> Result<Project, String> {
    let boards = book.boards_of(recipe);
    let name = &recipe.name;
    if !boards.contains(&board) {
        return Err(match boards[..] {
            [] => format!("{name} is no device: `cookbook take {name}`"),
            _ => format!(
                "{name} is there for these boards: {}, and not for {board}",
                boards.join(", ")
            ),
        });
    }
    let folder = format!("{}/{BOARDS}/{board}", recipe.page);
    let mut sources = sources_for_a_chip(book, &format!("{folder}/src/bin/{name}.rs"));
    let its_page = format!("{BOOK_ONLINE}/blob/main/{}", recipe.page);
    for text in sources.files.values_mut() {
        *text = text.replace("](../../../../", &format!("]({its_page}/"));
    }
    let mut others = held_by_the_code(book, &sources);
    for file in book.files_in(&folder) {
        let place = file.trim_start_matches(&folder).trim_start_matches('/');
        if !place.starts_with("src/") && place != "Cargo.toml" {
            others.insert(file.to_owned(), place.to_owned());
        }
    }
    for picture in ["cover.svg", "drawing.svg"] {
        others.insert(format!("{}/{name}/{picture}", recipe.page), picture.to_owned());
    }

    let mut places = sources.places.clone();
    places.extend(others.iter().map(|(file, place)| (file.clone(), place.clone())));
    let done =
        "The crates and the files of the device are here already: skip the steps that add them.";
    let readme = format!(
        "# {name}, on a board\n\nFrom the [Bitcoin 2050 cookbook]({its_page}/README.md), by `cookbook take {name} --board {board}`. \
         `src/firmware.rs` is the loop\nof the device: your sensors and your radio go there. `src/chip.rs`, and the files beside \
         `Cargo.toml`, are what changes with the chip.\n[Install the tools]({its_page}/{STEPS_FOR_A_BOARD}), plug the board, and:\n\n\
         ```sh\ncargo run --release\n```\n\nThe page that follows is the one of the book. Its commands are for the other end, on a \
         computer: `cookbook take {name}` makes that one.\n\n{}\n",
        section_of(book, recipe, &places, done)
    );
    let code: String = sources.files.values().map(|text| without_comments(text)).collect();
    let manifest = manifest_of(book, recipe, &folder, &code);
    Ok(Project {
        name: name.clone(),
        files: files_of(book, &sources, &others, readme, manifest),
        call: String::new(),
        other_modules: vec![],
        crates_of_the_caller: vec![],
        is_for_tests: false,
        crates_under_the_agpl: vec![],
        needs_a_c_compiler: false,
        title_of_the_steps: String::new(), // its page says it with the board
    })
}

/// The `Cargo.toml` of the board, without the crates that this device does not call.
fn manifest_of(book: &Book, recipe: &Recipe, folder: &str, code: &str) -> String {
    let manifest = book.text(&format!("{folder}/Cargo.toml"));
    let (before, crates) = manifest.split_once("[dependencies]\n").unwrap_or_default();
    let (_, features) = before.split_once("[workspace]\n\n").unwrap_or_default();
    let oldest_rust =
        before.lines().find(|line| line.starts_with("rust-version")).unwrap_or_default();
    let features = if code.contains("(feature = \"") { features } else { "" };
    let (crates, for_the_compiler) = crates.split_once("\n\n").unwrap_or_default();
    let is_used = |line: &&str| {
        let name = line.split_once(" = ").map_or("", |(name, _)| name);
        is_called(code, &name.replace('-', "_"))
    };
    let crates: Vec<&str> = crates.lines().filter(is_used).collect();
    [
        "[package]",
        &format!("name = \"{}\"", recipe.name),
        "version = \"0.1.0\"",
        "edition = \"2024\"",
        oldest_rust,
        "publish = false\n",
        "# Another processor than the one of your computer: it is in no other workspace.",
        "[workspace]\n",
        &(features.to_owned() + "[dependencies]"),
        &(crates.join("\n") + "\n"),
        for_the_compiler,
    ]
    .join("\n")
}
