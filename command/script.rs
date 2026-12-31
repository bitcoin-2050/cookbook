//! What `cookbook play` does for an example: the commands of its page, in their order, with the few things that the page says to
//! its reader and not to a shell. These are in `trades/plays.txt`.

use crate::book::{Book, Recipe};
use crate::shell::read;

const STAGE_DIRECTIONS: &str = "trades/plays.txt";

/// A command, and how it is played.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Act {
    pub command: String,
    /// It does not end by itself: it stays beside the next ones, as in another terminal.
    pub stays: Option<Stays>,
    /// What somebody types while it runs.
    pub typed: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stays {
    /// The next command waits for this text on its screen.
    pub until: String,
}

/// A hole in a command, `<token>`, and the command whose answer fills it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hole {
    pub mark: String,
    pub filled_by: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Script {
    pub acts: Vec<Act>,
    pub holes: Vec<Hole>,
    /// How long it takes, when that is more than a moment.
    pub time: String,
    /// What it cannot be played without: `a Bitcoin node`.
    pub asks: String,
}

/// A line of `plays.txt`: the word that it starts with, then what it is about, then the rest.
struct Direction {
    word: String,
    subject: String,
    details: Vec<String>,
}

/// The script of an example, or the direction that no longer matches its page.
pub fn script_of(book: &Book, recipe: &Recipe) -> Result<Script, String> {
    script_with(&directions_for(&book.text(STAGE_DIRECTIONS), &recipe.name), &recipe.section)
}

fn script_with(directions: &[Direction], section: &str) -> Result<Script, String> {
    let subjects = |word: &str| -> Vec<String> {
        let about = directions.iter().filter(|direction| direction.word == word);
        about.map(|direction| direction.subject.clone()).collect()
    };
    let mut commands = commands_to_try(section);
    if let Some(end) = subjects("ends").first() {
        let place = place_of(&commands, end)?;
        commands.truncate(place);
    }
    for left_out in subjects("leaves") {
        let place = place_of(&commands, &left_out)?;
        commands.remove(place);
    }
    let commands = [subjects("first"), commands, subjects("last")].concat();

    let mut script = Script {
        time: subjects("takes").concat(),
        asks: subjects("asks").concat(),
        ..Script::default()
    };
    script.acts = commands.into_iter().map(|command| Act { command, ..Act::default() }).collect();
    for direction in directions {
        script.follow(direction)?;
    }
    Ok(script)
}

impl Script {
    fn follow(&mut self, direction: &Direction) -> Result<(), String> {
        let details = &direction.details;
        match direction.word.as_str() {
            "stays" => {
                let until = details.concat();
                self.act(&direction.subject)?.stays = Some(Stays { until });
            }
            "types" => self.act(&direction.subject)?.typed.clone_from(details),
            "fills" => {
                let (mark, filled_by) = (direction.subject.clone(), details.concat());
                self.act(&filled_by)?;
                self.holes.push(Hole { mark, filled_by });
            }
            _ => {}
        }
        Ok(())
    }

    fn act(&mut self, start: &str) -> Result<&mut Act, String> {
        let commands: Vec<String> = self.acts.iter().map(|act| act.command.clone()).collect();
        Ok(&mut self.acts[place_of(&commands, start)?])
    }
}

/// The command that is this one, or else the first that starts so.
fn place_of(commands: &[String], start: &str) -> Result<usize, String> {
    let is_this_one = commands.iter().position(|command| command == start);
    let starts_so = || commands.iter().position(|command| command.starts_with(start));
    is_this_one.or_else(starts_so).ok_or_else(|| no_such_command(start))
}

fn no_such_command(start: &str) -> String {
    format!("{STAGE_DIRECTIONS}: no command of the page starts with `{start}`")
}

fn directions_for(text: &str, name: &str) -> Vec<Direction> {
    let heading = format!("[{name}]");
    let after = text.lines().skip_while(|line| *line != heading).skip(1);
    let lines = after.take_while(|line| !line.starts_with('['));
    lines.filter(|line| !line.is_empty() && !line.starts_with('#')).map(direction_in).collect()
}

fn direction_in(line: &str) -> Direction {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    // A command may hold a `|` of its own: only these take something after it.
    let has_details = ["stays", "types", "fills"].contains(&word);
    let mut parts = rest.split(" | ").map(|part| part.trim().to_owned());
    let (subject, details) = if has_details {
        (parts.next().unwrap_or_default(), parts.collect())
    } else {
        (rest.trim().to_owned(), vec![])
    };
    Direction { word: word.to_owned(), subject, details }
}

/// The commands of a page under "Try it", one by one.
pub fn commands_to_try(section: &str) -> Vec<String> {
    let mut parts = section.split("\n### ").skip(1);
    let Some(part) = parts.find(|part| part.starts_with("Try it")) else { return vec![] };
    let blocks = part.split("\n```sh\n").skip(1);
    let blocks = blocks.map(|block| block.split("\n```").next().unwrap_or_default());
    blocks.flat_map(commands_in).collect()
}

/// A command is a line, or several: a loop, a text between quotes, a line that ends with `\`.
fn commands_in(block: &str) -> Vec<String> {
    let mut commands: Vec<String> = vec![];
    let mut is_open = false;
    for line in block.lines() {
        match commands.last_mut().filter(|_| is_open) {
            Some(command) => command.push_str(&["\n", line].concat()),
            None => commands.push(line.to_owned()),
        }
        is_open = commands.last().is_some_and(|command| goes_on(command));
    }
    commands.retain(|command| !command.trim().is_empty());
    commands
}

fn goes_on(command: &str) -> bool {
    let read = read(command);
    let count = |searched: &str| read.words.iter().filter(|word| *word == searched).count();
    command.ends_with('\\') || read.ends_in_quotes || count("do") > count("done")
}
