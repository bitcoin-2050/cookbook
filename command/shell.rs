//! Reads a command as a shell does, as far as the pages need it: words, and quotes around them.

/// A command, cut in words. A quote around a word is taken off; one inside a word that has none is kept.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub words: Vec<String>,
    /// The last quote is not closed: the command goes on, on the next line.
    pub ends_in_quotes: bool,
}

pub fn read(command: &str) -> Read {
    let mut words = vec![];
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    for character in command.chars() {
        match quote {
            Some(open) if character == open => quote = None,
            None if character == '"' || character == '\'' => {
                quote = Some(character);
                word.get_or_insert_default();
            }
            None if character.is_whitespace() || character == ';' => words.extend(word.take()),
            _ => word.get_or_insert_default().push(character),
        }
    }
    words.extend(word);
    Read { words, ends_in_quotes: quote.is_some() }
}

/// Whether a command ends before a program that it starts: `backup & echo on its way`. In `a && b` and `a 2>&1`, the sign says something else.
pub fn leaves_something_at_work(command: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut before = ' ';
    let mut characters = command.chars().peekable();
    while let Some(character) = characters.next() {
        let next = characters.peek().copied().unwrap_or(' ');
        match quote {
            Some(open) if character == open => quote = None,
            None if character == '"' || character == '\'' => quote = Some(character),
            None if character == '&' && !"&><|".contains(before) && !"&>".contains(next) => {
                return true;
            }
            _ => {}
        }
        before = character;
    }
    false
}

/// Every word of a command that may be a program, wherever a shell starts one: `a && b "$(c)"` gives `a`, `b` and `c`.
pub fn names_in(command: &str) -> impl Iterator<Item = &str> {
    let ends_a_name =
        |character: char| character.is_whitespace() || "|&;()\"'$`".contains(character);
    command.split(ends_a_name).filter(|word| !word.is_empty())
}

/// Whether a command names a folder where this file is: `trades/night-sync/sample/catalogue` for `…/catalogue/packs/fares.txt`.
pub fn reads_the_folder_of(command: &str, file: &str) -> bool {
    let is_above = |word: &str| {
        word.contains('/') && file.strip_prefix(word).is_some_and(|rest| rest.starts_with('/'))
    };
    names_in(command).any(is_above)
}

/// The programs that a command starts: the first word of each of its parts. In `curl -H "Accept: zstd" $(link)`, they are `curl` and `link`.
pub fn programs_in(command: &str) -> Vec<String> {
    /// After these, a shell expects a command again.
    const BEFORE_A_COMMAND: [&str; 5] = ["do", "then", "else", "if", "while"];
    let mut programs = vec![];
    let mut word = String::new();
    let mut is_first = true;
    let mut quote: Option<char> = None;
    // The quotes that were open around each `$(`.
    let mut around: Vec<Option<char>> = vec![];
    let mut before = ' ';
    // The blank at the end closes the last word.
    for character in command.chars().chain([' ']) {
        let opens_a_command = character == '(' && before == '$' && quote != Some('\'');
        let ends_a_part = quote.is_none() && "|&;(\n".contains(character);
        let closes_a_command = quote.is_none() && character == ')';
        if opens_a_command
            || ends_a_part
            || closes_a_command
            || (quote.is_none() && character == ' ')
        {
            let ended = std::mem::take(&mut word);
            let ended = ended.trim_end_matches('$');
            if is_first && !ended.is_empty() {
                programs.push(ended.to_owned());
            }
            is_first = match character {
                ' ' => (is_first && ended.is_empty()) || BEFORE_A_COMMAND.contains(&ended),
                _ => !closes_a_command,
            };
            if opens_a_command {
                around.push(quote.take());
            } else if closes_a_command {
                quote = around.pop().flatten();
            }
        } else if quote == Some(character) {
            quote = None;
        } else if quote.is_none() && (character == '"' || character == '\'') {
            quote = Some(character);
        } else {
            word.push(character);
        }
        before = character;
    }
    programs.retain(|program| !BEFORE_A_COMMAND.contains(&program.as_str()));
    programs
}
