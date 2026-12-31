//! A plan that people read and sign: a small text, one thing a line, its word first. `block 110` gives the block.

use std::collections::HashMap;

/// What each word was given, in the order of the lines.
pub struct PlanLines<'text> {
    found: HashMap<&'text str, Vec<String>>,
}

impl<'text> PlanLines<'text> {
    /// `words` are those that a plan may have: a word that you mistyped is told, and not left out.
    pub fn read(text: &'text str, words: &[&str]) -> Result<Self, String> {
        // Some editors put a mark before the first word, that nobody sees.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut found: HashMap<&str, Vec<String>> = HashMap::new();
        for (number, line) in (1..).zip(text.lines().map(str::trim)) {
            if line.is_empty() {
                continue;
            }
            let (word, value) = line.split_once(' ').unwrap_or((line, ""));
            if !words.contains(&word) {
                return Err(format!("line {number}: `{word}` is no word of a plan"));
            }
            let value = value.trim();
            if value.is_empty() {
                return Err(format!("line {number}: nothing is said after `{word}`"));
            }
            let values = found.entry(word).or_default();
            if values.iter().any(|known| known.eq_ignore_ascii_case(value)) {
                return Err(format!("line {number}: `{line}` is there twice"));
            }
            values.push(value.to_owned());
        }
        Ok(Self { found })
    }

    /// The value of a word that has one line, and no more.
    pub fn once(&mut self, word: &str) -> Result<String, String> {
        let mut values = self.all(word);
        match (values.pop(), values.is_empty()) {
            (Some(value), true) => Ok(value),
            (Some(_), false) => Err(format!("the plan has two lines `{word}`")),
            (None, _) => Err(format!("the plan has no line `{word}`")),
        }
    }

    pub fn number(&mut self, word: &str) -> Result<usize, String> {
        whole_number(&self.once(word)?)
    }

    /// The values of a word that may have several lines.
    pub fn all(&mut self, word: &str) -> Vec<String> {
        self.found.remove(word).unwrap_or_default()
    }
}

pub fn whole_number(text: &str) -> Result<usize, String> {
    text.parse().map_err(|_| format!("`{text}`: a whole number is expected"))
}
