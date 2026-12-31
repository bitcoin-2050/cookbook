//! Finds a program by what somebody types.

use crate::book::{Book, Need, Recipe};

/// What a word is worth, by the place where it is.
const IN_THE_NAME: usize = 8;
const IN_THE_NEEDS: usize = 5;
const IN_THE_TITLE: usize = 4;
const IN_THE_SITUATION: usize = 1;
/// What somebody has, or searches for, was said by us in the same words.
const ALL_IN_ONE_NEED: usize = 40;
/// And how many times that, when it is there whole: `compress` is in `compress-files`, and `compressed` only begins as it does.
const WHOLE: usize = 3;
const ONLY_ITS_BEGINNING: usize = 1;

/// Words that say nothing of what is searched for.
const EMPTY_WORDS: [&str; 24] = [
    "a", "an", "and", "at", "between", "by", "for", "from", "how", "i", "in", "into", "is", "it",
    "must", "my", "of", "on", "or", "that", "the", "to", "what", "with",
];

/// From that many words on, a program that lacks one of them is shown too: somebody told us a whole need, in words of their own.
const WORDS_OF_A_SENTENCE: usize = 3;

/// The recipes that hold these words, the best first. One that lacks a word comes only when none has them all, or behind a whole sentence.
pub fn search<'book>(book: &'book Book, typed: &str) -> Vec<&'book Recipe> {
    let mut searched = words_of(typed);
    searched.retain(|word| !EMPTY_WORDS.contains(&word.as_str()));
    let mut found: Vec<Found> = book.recipes.iter().map(Found::nothing_in).collect();
    for word in &searched {
        let mut worth: Vec<usize> =
            book.recipes.iter().map(|recipe| worth_of(word, recipe)).collect();
        // A word that is nowhere at the start of a page may be further down, beside its commands.
        if worth.iter().all(|worth| *worth == 0) {
            let further = |recipe: &Recipe| nearness(word, &what_follows_the_situation(recipe));
            worth = book.recipes.iter().map(further).collect();
        }
        let holders = worth.iter().filter(|worth| **worth > 0).count();
        // A word that few programs have says more than one that is everywhere.
        let rarity = (book.recipes.len() / holders.max(1)).max(1).ilog2() as usize + 1;
        for (one, worth) in found.iter_mut().zip(worth) {
            one.words += usize::from(worth > 0);
            one.worth += worth * rarity;
        }
    }
    for one in &mut found {
        let has_them_all = |need: &Need| searched.iter().all(|word| nearness(word, &need.said) > 0);
        if searched.len() > 1 && one.recipe.needs.iter().any(has_them_all) {
            one.worth += ALL_IN_ONE_NEED;
        }
    }
    let most = found.iter().map(|one| one.words).max().unwrap_or(0);
    let is_a_sentence = searched.len() >= WORDS_OF_A_SENTENCE && most > 1;
    let fewest = if is_a_sentence { most - 1 } else { most };
    found.retain(|one| one.words > 0 && one.words >= fewest);
    found.sort_by_key(|one| std::cmp::Reverse(one.worth));
    found.into_iter().map(|one| one.recipe).collect()
}

struct Found<'book> {
    recipe: &'book Recipe,
    /// How many of the words it has.
    words: usize,
    worth: usize,
}

impl<'book> Found<'book> {
    fn nothing_in(recipe: &'book Recipe) -> Self {
        Self { recipe, words: 0, worth: 0 }
    }
}

/// The programs whose name was typed with a slip: `jobqueue`, `gfit-cards`. The nearest first.
pub fn names_near<'book>(book: &'book Book, typed: &str) -> Vec<&'book Recipe> {
    /// One slip for that many letters: past it, it is another word.
    const LETTERS_FOR_A_SLIP: usize = 4;
    let letters_of = |name: &str| -> Vec<char> {
        name.to_lowercase().chars().filter(|letter| letter.is_alphanumeric()).collect()
    };
    let typed = letters_of(typed);
    let slips = |recipe: &Recipe| slips_between(&typed, &letters_of(&recipe.name));
    let mut near: Vec<(usize, &Recipe)> =
        book.recipes.iter().map(|recipe| (slips(recipe), recipe)).collect();
    near.retain(|(slips, _)| slips * LETTERS_FOR_A_SLIP <= typed.len());
    near.sort_by_key(|(slips, _)| *slips);
    near.into_iter().map(|(_, recipe)| recipe).collect()
}

/// How many letters to add, to take away or to change to go from one word to the other. Two that changed places count for two.
fn slips_between(one: &[char], other: &[char]) -> usize {
    // The slips from the beginning of `one` to each beginning of `other`.
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (index, letter) in one.iter().enumerate() {
        let mut before = row[0];
        row[0] = index + 1;
        for (place, wanted) in other.iter().enumerate() {
            let changed = before + usize::from(letter != wanted);
            before = row[place + 1];
            row[place + 1] = changed.min(before + 1).min(row[place] + 1);
        }
    }
    row[other.len()]
}

fn worth_of(searched: &str, recipe: &Recipe) -> usize {
    let places = [
        (recipe.name.as_str(), IN_THE_NAME),
        (&recipe.title, IN_THE_TITLE),
        (situation_in(&recipe.section), IN_THE_SITUATION),
    ];
    let in_the_places: usize =
        places.into_iter().map(|(text, worth)| worth * nearness(searched, text)).sum();
    // The list names the best one first.
    let in_a_need =
        |need: &Need| (IN_THE_NEEDS * nearness(searched, &need.said)).saturating_sub(need.place);
    in_the_places + recipe.needs.iter().map(in_a_need).max().unwrap_or(0)
}

/// How near the words of a text come to this one: 0 when none is like it.
fn nearness(searched: &str, text: &str) -> usize {
    let words = words_of(text);
    let nearest = words.iter().filter(|word| is_the_same(searched, word));
    let is_whole = |word: &String| without_its_s(word) == without_its_s(searched);
    nearest.map(|word| if is_whole(word) { WHOLE } else { ONLY_ITS_BEGINNING }).max().unwrap_or(0)
}

/// The situation, and how it works: what the page says before it is all commands and code.
fn situation_in(section: &str) -> &str {
    section.split("\n### ").next().unwrap_or_default()
}

/// The sentences between the commands and the code.
fn what_follows_the_situation(recipe: &Recipe) -> String {
    let rest = &recipe.section[situation_in(&recipe.section).len()..];
    rest.split("\n```").step_by(2).collect::<Vec<_>>().join("\n")
}

/// `photos` is `photo`.
fn without_its_s(word: &str) -> &str {
    word.strip_suffix('s').unwrap_or(word)
}

pub fn words_of(text: &str) -> Vec<String> {
    let words = text.split(|character: char| !character.is_alphanumeric());
    words.filter(|word| !word.is_empty()).map(str::to_lowercase).collect()
}

/// `photo` finds `photos`, `photos` finds `photo`, and `encrypt` finds `encrypted`. `ip` does not find `ipc`, nor `heart`
/// `heartbeat`.
pub fn is_the_same(searched: &str, word: &str) -> bool {
    /// Below this, the beginning of a word is no word.
    const SHORTEST_BEGINNING: usize = 4;
    /// The letters of `ing`, of `ion`: past them, it is another word.
    const LONGEST_END: usize = 3;
    let (searched, word) = (without_its_s(searched), without_its_s(word));
    match word.strip_prefix(searched) {
        Some("") => true,
        Some(end) => searched.len() >= SHORTEST_BEGINNING && end.len() <= LONGEST_END,
        None => false,
    }
}
