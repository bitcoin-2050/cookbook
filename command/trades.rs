//! The trades of `trades/trades.txt`: the doors of the book, and the examples behind each.

use crate::book::Book;
use crate::search::{is_the_same, words_of};

const LIST_OF_THE_TRADES: &str = "trades/trades.txt";
/// The part of the list for the examples that are behind no door.
const NO_DOOR: &str = "none";

/// Who comes in, and what we have for them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Door {
    pub name: String,
    pub title: String,
    pub who: String,
    pub says: String,
    /// What somebody of this trade may type in place of its name.
    pub words: Vec<String>,
    pub examples: Vec<Example>,
    /// Those that the page names under its table.
    pub also: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// The program: `heart-patch`.
    pub name: String,
    /// What somebody of this trade has: `a sensor on the heart of a patient`.
    pub have: String,
    /// What to look at while it plays. Empty when an earlier door says it.
    pub see: String,
}

/// Every door, in the order of the front page.
pub fn doors_of(book: &Book) -> Vec<Door> {
    doors_in(&book.text(LIST_OF_THE_TRADES))
}

fn doors_in(list: &str) -> Vec<Door> {
    let mut doors: Vec<Door> = vec![];
    for line in list.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if let Some((name, title)) = line.strip_prefix('[').and_then(|rest| rest.split_once("] ")) {
            let (name, title) = (name.to_owned(), title.to_owned());
            doors.push(Door { name, title, ..Door::default() });
        } else if let Some(door) = doors.last_mut() {
            door.read(line);
        }
    }
    doors.retain(|door| door.name != NO_DOOR);
    doors
}

impl Door {
    fn read(&mut self, line: &str) {
        if let [name, have, said @ ..] = &line.split(" | ").collect::<Vec<_>>()[..] {
            let see = said.first().copied().unwrap_or_default();
            let [name, have, see] = [*name, *have, see].map(str::to_owned);
            self.examples.push(Example { name, have, see });
            return;
        }
        let (field, value) = line.split_once(' ').unwrap_or((line, ""));
        let value = value.trim();
        let names = || value.split(", ").map(str::to_owned).collect();
        match field {
            "who" => value.clone_into(&mut self.who),
            "says" => value.clone_into(&mut self.says),
            "words" => self.words = names(),
            "also" => self.also = names(),
            _ => {}
        }
    }

    /// Whether somebody who types this word is of this trade.
    fn is_named_by(&self, word: &str) -> bool {
        let known = [&self.name, &self.title, &self.who].map(String::as_str);
        let mut known = known.into_iter().chain(self.words.iter().map(String::as_str));
        known.any(|text| words_of(text).iter().any(|its_word| is_the_same(word, its_word)))
    }
}

/// The door of this name, or those that these words lead to: `hospital`, `power plant`.
pub fn doors_for<'doors>(doors: &'doors [Door], typed: &str) -> Vec<&'doors Door> {
    if let Some(door) = doors.iter().find(|door| door.name == typed.to_lowercase()) {
        return vec![door];
    }
    let mut words = words_of(typed);
    // "a", "of", "and": who comes in says them too.
    words.retain(|word| word.len() > 2 && word != "and" && word != "the");
    let is_for_all_the_words = |door: &&Door| words.iter().all(|word| door.is_named_by(word));
    if words.is_empty() {
        return vec![];
    }
    doors.iter().filter(is_for_all_the_words).collect()
}

/// What to look at in an example, wherever it is said first.
pub fn what_is_seen<'doors>(doors: &'doors [Door], name: &str) -> Option<&'doors str> {
    let mut examples = doors.iter().flat_map(|door| &door.examples);
    let example = examples.find(|example| example.name == name && !example.see.is_empty())?;
    Some(&example.see)
}

/// The width of a terminal that nobody has made larger.
const WIDTH: usize = 96;

/// What `cookbook trades` shows: a line for each door.
pub fn list_of(doors: &[Door]) -> String {
    let width = doors.iter().map(|door| door.name.len()).max().unwrap_or(0);
    let mut lines: Vec<String> = vec![];
    for door in doors {
        lines.push(format!("{:width$}  {}", door.name, door.title));
        lines.push(format!("{:width$}  {}\n", "", door.who));
    }
    let first = doors.first().map_or("health", |door| &door.name);
    lines.push(format!(
        "`cookbook trade {first}` shows the examples of one. None is yours? `cookbook find <words>` looks in the whole book."
    ));
    lines.join("\n")
}

/// What `cookbook trade <name>` shows: what somebody has, the example, and what there is to see.
pub fn page_of(door: &Door, doors: &[Door]) -> String {
    let mut lines = vec![format!("{}: {}\n", door.title, door.who)];
    for Example { name, have, .. } in &door.examples {
        lines.push(format!("{name}: {have}"));
        lines.push(wrapped(what_is_seen(doors, name).unwrap_or_default()) + "\n");
    }
    if !door.also.is_empty() {
        lines.push(format!("Also: {}\n", door.also.join(", ")));
    }
    let first = door.examples.first().map_or("", |example| &example.name);
    lines.push(format!(
        "`cookbook play {first}` plays the first one here, `cookbook test {first}` plays its tests, and\n\
         `cookbook take {first}` makes a project of it."
    ));
    lines.join("\n")
}

/// A text on lines that a terminal shows whole, a little to the right.
fn wrapped(text: &str) -> String {
    const MARGIN: &str = "    ";
    let mut lines = vec![MARGIN.to_owned()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().filter(|line| line.len() + word.len() < WIDTH);
        match line {
            Some(line) if line == MARGIN => line.push_str(word),
            Some(line) => line.push_str(&[" ", word].concat()),
            None => lines.push([MARGIN, word].concat()),
        }
    }
    lines.join("\n")
}
