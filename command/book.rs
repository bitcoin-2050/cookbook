//! The book: its files, and what the pages say of each program.

use std::collections::BTreeMap;

use crate::search::words_of;
use crate::trades::doors_of;

/// Every file of the book that a project may need, under its name from the root of the book.
const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// The folder of a page for the projects of its boards.
pub const BOARDS: &str = "boards";

/// The page that lists every program, by what somebody has, then by a word.
const PAGE_OF_ALL: &str = "trades/all.md";
const HEADING_OF_THE_WORDS: &str = "Find it by a word";
const HEADING_OF_THE_NEEDS: &str = "What do you have?";
const PLACE_OF_WHAT_IS_NOT_HERE: &str = "what-is-not-here";

pub struct Book {
    files: BTreeMap<&'static str, &'static [u8]>,
    pub recipes: Vec<Recipe>,
    shelves: Vec<String>,
}

/// A program of the book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub name: String,
    /// The folder of its page: `p2p`.
    pub page: String,
    /// The name of its `main.rs` in the book.
    pub main: String,
    /// The heading of its section in the page.
    pub title: String,
    /// Its section, without the heading.
    pub section: String,
    /// What the lists say of it: `files to make smaller`, what somebody of a trade has, or the words that people search for.
    pub needs: Vec<Need>,
    /// The part of the list where it is: `Files and folders`.
    pub shelf: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub said: String,
    /// How many programs the list names before this one, for the same need.
    pub place: usize,
}

impl Book {
    pub fn open() -> Self {
        let files = FILES.iter().copied().collect();
        let mut book = Self { files, recipes: vec![], shelves: vec![] };
        let list = book.text(PAGE_OF_ALL);
        let shelves = lines_of(&list, HEADING_OF_THE_NEEDS);
        let words = lines_of(&list, HEADING_OF_THE_WORDS);
        let doors = doors_of(&book);
        book.shelves = shelves.iter().map(|line| line.shelf.clone()).collect();
        book.shelves.dedup();
        let manifests: Vec<&str> =
            book.files.keys().copied().filter(|name| name.ends_with("/Cargo.toml")).collect();
        for manifest in manifests {
            let page = manifest.trim_end_matches("/Cargo.toml");
            let sections = sections_of(&book.text(&format!("{page}/README.md")));
            for (name, main) in programs_of(&book.text(manifest)) {
                // A program without a drawing is a tool of the page, and not a recipe.
                let its_drawing = format!("]({name}/drawing.svg)");
                let its_section = sections.iter().find(|(_, text)| text.contains(&its_drawing));
                let Some((title, section)) = its_section else { continue };
                let on_a_shelf = shelves.iter().filter(|line| line.recipe == name);
                let needs = on_a_shelf.clone().map(Line::as_a_need);
                let searched = words.iter().filter(|line| line.recipe == name);
                let searched = searched.map(Line::as_a_need);
                let examples = doors.iter().flat_map(|door| &door.examples);
                let of_a_trade = examples.filter(|example| example.name == name);
                let of_a_trade =
                    of_a_trade.map(|example| Need { said: example.have.clone(), place: 0 });
                book.recipes.push(Recipe {
                    needs: needs.chain(searched).chain(of_a_trade).collect(),
                    shelf: on_a_shelf.map(|line| line.shelf.clone()).next().unwrap_or_default(),
                    main: format!("{page}/{main}"),
                    page: page.to_owned(),
                    title: title.clone(),
                    section: section.clone(),
                    name,
                });
            }
        }
        book
    }

    pub fn recipe(&self, name: &str) -> Option<&Recipe> {
        self.recipes.iter().find(|recipe| recipe.name == name)
    }

    /// The boards that the book has a firmware for: `nrf52840`.
    pub fn boards_of(&self, recipe: &Recipe) -> Vec<&'static str> {
        let end = format!("/src/bin/{}.rs", recipe.name);
        let folder = format!("{}/{BOARDS}/", recipe.page);
        let names = self.files.keys().copied();
        names.filter_map(|name| name.strip_prefix(&folder)?.strip_suffix(&end)).collect()
    }

    /// The headings of the list over the recipes, in its order.
    pub fn shelves(&self) -> &[String] {
        &self.shelves
    }

    /// Whether the book says of one of these words that it is not here.
    pub fn does_without(&self, searched: &str) -> bool {
        let said = part_at(&self.text(PAGE_OF_ALL), PLACE_OF_WHAT_IS_NOT_HERE).unwrap_or_default();
        let said = words_of(&said);
        words_of(searched).iter().any(|word| said.contains(word))
    }

    pub fn every_file(&self) -> impl Iterator<Item = (&'static str, &'static [u8])> {
        self.files.iter().map(|(name, bytes)| (*name, *bytes))
    }

    pub fn has(&self, name: &str) -> bool {
        self.files.contains_key(name)
    }

    pub fn bytes(&self, name: &str) -> &'static [u8] {
        self.files.get(name).copied().unwrap_or_default()
    }

    /// The text of a file. Git gives other ends of lines on Windows, and here they are all the same.
    pub fn text(&self, name: &str) -> String {
        String::from_utf8_lossy(self.bytes(name)).replace("\r\n", "\n")
    }

    /// The files of a folder of the book, and of those in it.
    pub fn files_in(&self, folder: &str) -> Vec<&'static str> {
        let folder = format!("{}/", folder.trim_end_matches('/'));
        self.files.keys().copied().filter(|name| name.starts_with(&folder)).collect()
    }
}

/// The programs that a `Cargo.toml` of the book declares: the name of each, and its `main.rs`.
fn programs_of(manifest: &str) -> Vec<(String, String)> {
    let value_of = |block: &str, key: &str| {
        let start = format!("{key} = \"");
        let line = block.lines().find_map(|line| line.strip_prefix(&start))?;
        Some(line.trim_end_matches('"').to_owned())
    };
    let blocks = manifest.split("[[bin]]").skip(1);
    blocks.filter_map(|block| Some((value_of(block, "name")?, value_of(block, "path")?))).collect()
}

/// The sections of a page: the heading of each, and its text. A `#` in a command is no heading.
pub fn sections_of(page: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = vec![];
    let mut in_code = false;
    for line in page.lines() {
        in_code ^= line.starts_with("```");
        if let Some(title) = line.strip_prefix("## ").filter(|_| !in_code) {
            sections.push((title.to_owned(), String::new()));
        } else if let Some((_, text)) = sections.last_mut() {
            text.push_str(line);
            text.push('\n');
        }
    }
    sections
}

/// What a link to a heading says of it: `## In your project` is `in-your-project`.
pub fn place_of(heading: &str) -> String {
    let kept = heading.to_lowercase();
    let kept = kept.chars().filter(|letter| letter.is_alphanumeric() || " -_".contains(*letter));
    kept.collect::<String>().replace(' ', "-")
}

/// What a page has under the heading that a link names, down to the next heading that is as large.
pub fn part_at(page: &str, place: &str) -> Option<String> {
    let size_of = |line: &str| {
        let size = line.chars().take_while(|character| *character == '#').count();
        (size > 0 && line[size..].starts_with(' ')).then_some(size)
    };
    let mut in_code = false;
    let mut size_of_the_part = None;
    let mut part = String::new();
    for line in page.lines() {
        in_code ^= line.starts_with("```");
        if let Some(size) = size_of(line).filter(|_| !in_code) {
            if size_of_the_part.is_some_and(|its_size| size <= its_size) {
                break;
            }
            if size_of_the_part.is_none() && place_of(line[size..].trim()) == place {
                size_of_the_part = Some(size);
                continue;
            }
        }
        if size_of_the_part.is_some() {
            part.push_str(&[line, "\n"].concat());
        }
    }
    size_of_the_part.map(|_| part)
}

/// A line of a table of the list: what somebody has, or searches for, and the program for it.
struct Line {
    shelf: String,
    need: String,
    recipe: String,
    place: usize,
}

impl Line {
    fn as_a_need(&self) -> Need {
        Need { said: self.need.clone(), place: self.place }
    }
}

fn lines_of(list: &str, heading: &str) -> Vec<Line> {
    let sections = sections_of(list);
    let Some((_, section)) = sections.iter().find(|(title, _)| title == heading) else {
        return vec![];
    };
    let mut lines = vec![];
    let mut shelf = String::new();
    for line in section.lines() {
        if let Some(title) = line.strip_prefix("### ") {
            title.clone_into(&mut shelf);
        }
        let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
        let [need, programs] = cells[..] else { continue };
        for (place, recipe) in names_of_the_links(programs).into_iter().enumerate() {
            lines.push(Line { shelf: shelf.clone(), need: need.to_owned(), recipe, place });
        }
    }
    lines
}

/// `[a](…), [b](…)` gives `a` and `b`. The star of a license is a link too, and no name.
fn names_of_the_links(text: &str) -> Vec<String> {
    let is_a_star = |link: &&str| link.starts_with("\\*]");
    let starts =
        text.split('[').skip(1).filter(|link| !is_a_star(link) && link.contains("README.md"));
    starts.filter_map(|link| Some(link.split_once("](")?.0.to_owned())).collect()
}
