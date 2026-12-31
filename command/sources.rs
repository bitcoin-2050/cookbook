//! The Rust files of a program, and which of them can be called from another program.
//!
//! In the book, a file that several programs share stands beside them: `#[path = "../shared/nodes.rs"] mod nodes;`. In a project,
//! all are in `src`. Those that lean on nothing of `main.rs` make the library, and `main.rs` calls it as any other program does.

use std::collections::{BTreeMap, BTreeSet};

use crate::book::Book;

/// The width of the lines of the book.
const LINE_WIDTH: usize = 100;

pub struct Sources {
    /// The name of each file in `src`, and its text.
    pub files: BTreeMap<String, String>,
    /// Where each file of the book went: `p2p/shared/nodes.rs` is now `src/nodes.rs`.
    pub places: BTreeMap<String, String>,
    /// The modules that another program can call, and the name of the library that has them.
    pub library: Vec<String>,
    pub library_name: String,
}

/// A line `mod name;`, with what is written over it.
#[derive(Debug, PartialEq, Eq)]
struct Declaration {
    module: String,
    /// The file, from the root of the book.
    file: String,
    first_line: usize,
    last_line: usize,
    is_only_for_the_tests: bool,
}

/// The modules of a program: the name of each, and its text.
type Modules = BTreeMap<String, String>;

/// All that `main` needs of the book for a chip: there it is one program, and nobody calls it.
pub fn sources_for_a_chip(book: &Book, main: &str) -> Sources {
    let main_text = book.text(main);
    let (modules, places) = gathered(book, main, &main_text);
    let main_text = main_file(main, &main_text, &BTreeSet::new(), "", &modules);
    let texts = modules.iter().map(|(name, text)| (name, with_its_files_beside(text)));
    let mut files: BTreeMap<String, String> =
        texts.map(|(name, text)| (format!("{name}.rs"), text)).collect();
    files.insert("main.rs".to_owned(), main_text);
    Sources { files, places, library: vec![], library_name: String::new() }
}

/// All that `main` needs of the book, for a project named `package`.
pub fn sources_of(book: &Book, main: &str, package: &str) -> Sources {
    let main_text = book.text(main);
    let (modules, places) = gathered(book, main, &main_text);
    let of_main = declarations_of(main, &main_text);
    let of_main = of_main.into_iter().filter(|declaration| !declaration.is_only_for_the_tests);
    let of_main: BTreeSet<String> = of_main.map(|declaration| declaration.module).collect();
    let library = library_among(&of_main, &modules);
    let library_name = library_name_of(package, &modules);

    let mut files = BTreeMap::new();
    for (name, text) in &modules {
        let mut text = with_its_files_beside(text);
        // `main.rs` is another program than the library, and calls only what is public.
        if library.contains(name) || !of_main.contains(name) {
            text = text.replace("pub(crate) ", "pub ");
        }
        files.insert(format!("{name}.rs"), text);
    }
    files.insert("lib.rs".to_owned(), library_file(package, &library, &modules));
    let main_text = main_file(main, &main_text, &library, &library_name, &modules);
    files.insert("main.rs".to_owned(), main_text);

    Sources { files, places, library: library.into_iter().collect(), library_name }
}

/// The modules of `main`, and where each file goes.
fn gathered(book: &Book, main: &str, main_text: &str) -> (Modules, BTreeMap<String, String>) {
    let mut modules = Modules::new();
    let mut places = BTreeMap::from([(main.to_owned(), "src/main.rs".to_owned())]);
    follow(book, main, main_text, &mut modules, &mut places);
    (modules, places)
}

/// Goes from a file to those that it declares, and so on.
fn follow(
    book: &Book,
    file: &str,
    text: &str,
    modules: &mut Modules,
    places: &mut BTreeMap<String, String>,
) {
    for declaration in declarations_of(file, text) {
        if declaration.is_only_for_the_tests {
            continue;
        }
        let its_text = book.text(&declaration.file);
        places.insert(declaration.file.clone(), format!("src/{}.rs", declaration.module));
        follow(book, &declaration.file, &its_text, modules, places);
        let kept = lines_without(&its_text, &declarations_of(&declaration.file, &its_text));
        modules.insert(declaration.module, kept);
    }
}

fn declarations_of(file: &str, text: &str) -> Vec<Declaration> {
    let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let lines: Vec<&str> = text.lines().collect();
    let mut declarations = vec![];
    for (last_line, line) in lines.iter().enumerate() {
        let after_mod = line.trim_start_matches("pub(crate) ").trim_start_matches("pub ");
        let Some(name) = after_mod.strip_prefix("mod ").and_then(|rest| rest.strip_suffix(';'))
        else {
            continue;
        };
        let first_line = first_line_of_the_attributes(&lines, last_line);
        let attributes = &lines[first_line..last_line];
        let path = attributes.iter().find_map(|line| {
            line.strip_prefix("#[path = \"").and_then(|rest| rest.strip_suffix("\"]"))
        });
        declarations.push(Declaration {
            file: joined(folder, path.unwrap_or(&format!("{name}.rs"))),
            module: name.to_owned(),
            first_line,
            last_line,
            is_only_for_the_tests: attributes.iter().any(|line| is_of_the_tests(line)),
        });
    }
    declarations
}

/// `#[cfg(test)]`, and `#[cfg(all(test, unix))]`.
fn is_of_the_tests(attribute: &str) -> bool {
    ["#[cfg(test)]", "#[cfg(all(test, "].iter().any(|start| attribute.starts_with(start))
}

/// Where what is written over a declaration starts: its attributes, and what is said of it. An attribute may take several lines: `#[allow(`, then
/// `)]` below.
fn first_line_of_the_attributes(lines: &[&str], declaration: usize) -> usize {
    let mut first_line = declaration;
    let mut is_in_an_attribute = false;
    for index in (0..declaration).rev() {
        if lines[index].starts_with("#[") || lines[index].starts_with("///") {
            first_line = index;
            is_in_an_attribute = false;
        } else if lines[index] == ")]" {
            is_in_an_attribute = true;
        } else if !is_in_an_attribute {
            break;
        }
    }
    first_line
}

/// `p2p/send-file` and `../shared/nodes.rs` give `p2p/shared/nodes.rs`.
pub fn joined(folder: &str, path: &str) -> String {
    let mut words: Vec<&str> = folder.split('/').filter(|word| !word.is_empty()).collect();
    for word in path.split('/') {
        match word {
            ".." => {
                words.pop();
            }
            "." | "" => {}
            name => words.push(name),
        }
    }
    words.join("/")
}

/// The text of a file of `src`: every other one is beside it, so no declaration says where, and the tests stay in the book.
fn lines_without(text: &str, declarations: &[Declaration]) -> String {
    let mut kept = String::with_capacity(text.len());
    for (index, line) in text.lines().enumerate() {
        let its_declaration = declarations
            .iter()
            .find(|declaration| (declaration.first_line..=declaration.last_line).contains(&index));
        if let Some(declaration) = its_declaration {
            if declaration.is_only_for_the_tests {
                continue;
            }
            if line.starts_with("#[path = ") {
                // A module of `town.rs` is looked for in the folder `town`, unless it is told where to be.
                kept.push_str(&["#[path = \"", &declaration.module, ".rs\"]\n"].concat());
                continue;
            }
        }
        kept.push_str(line);
        kept.push('\n');
    }
    kept.trim_end().to_owned() + "\n"
}

/// Among the modules that `main.rs` declares, those that lean on nothing of it, themselves and those that they call.
fn library_among(of_main: &BTreeSet<String>, modules: &Modules) -> BTreeSet<String> {
    let mut library = of_main.clone();
    loop {
        let leans_on_main = |name: &&String| {
            let called = called_from_the_root(&modules[*name]);
            called.iter().any(|item| !library.contains(item))
        };
        let Some(name) = library.iter().find(leans_on_main).cloned() else {
            return library;
        };
        library.remove(&name);
    }
}

/// What a module takes from the root of its program: `nodes` in `crate::nodes::print`, or in `use super::{nodes::print, …}`.
fn called_from_the_root(text: &str) -> BTreeSet<String> {
    let code = without_comments(text);
    let mut called = BTreeSet::new();
    for root in ["crate::", "super::"] {
        for rest in code.split(root).skip(1) {
            if let Some(group) = rest.strip_prefix('{') {
                called.extend(names_of_a_group(group));
            } else {
                called.insert(first_word(rest));
            }
        }
    }
    called.remove("");
    called
}

/// The first name of each item of `{a::b, c::{d, e}, f}`, after its first brace.
fn names_of_a_group(text: &str) -> Vec<String> {
    let mut depth = 0;
    let mut names = vec![first_word(text.trim_start())];
    for (index, character) in text.char_indices() {
        match character {
            '{' => depth += 1,
            '}' if depth == 0 => break,
            '}' => depth -= 1,
            ',' if depth == 0 => names.push(first_word(text[index + 1..].trim_start())),
            _ => {}
        }
    }
    names
}

fn first_word(text: &str) -> String {
    text.chars().take_while(|&character| character.is_alphanumeric() || character == '_').collect()
}

pub fn without_comments(text: &str) -> String {
    let lines = text.lines().filter(|line| !line.trim_start().starts_with("//"));
    lines.collect::<Vec<_>>().join("\n")
}

/// Is `name` used in this code, as the start of a path?
pub fn is_called(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(start, _)| {
        let is_in_a_word = |character: char| character.is_alphanumeric() || character == '_';
        let after = &code[start + name.len()..];
        !code[..start].ends_with(is_in_a_word)
            && ["::", ";", " as "].iter().any(|mark| after.starts_with(mark))
    })
}

fn library_file(package: &str, library: &BTreeSet<String>, modules: &Modules) -> String {
    let mut lines = vec![format!("//! What `{package}` is made of, for your own programs.\n")];
    // The files for a chip name `alloc`, that a program without a system has too.
    if library.iter().any(|name| is_called(&without_comments(&modules[name]), "alloc")) {
        lines.push("extern crate alloc;\n".to_owned());
    }
    lines.extend(library.iter().map(|name| format!("pub mod {name};")));
    lines.join("\n") + "\n"
}

/// `main.rs`, that calls the library where the book declares the modules.
fn main_file(
    main: &str,
    text: &str,
    library: &BTreeSet<String>,
    library_name: &str,
    modules: &Modules,
) -> String {
    let declarations = declarations_of(main, text);
    let from_the_library = |declaration: &Declaration| library.contains(&declaration.module);
    let mut kept_lines: Vec<String> = vec![];
    let mut place_of_the_call = None;
    for (index, line) in text.lines().enumerate() {
        let its_declaration = declarations
            .iter()
            .find(|declaration| (declaration.first_line..=declaration.last_line).contains(&index));
        match its_declaration {
            Some(declaration) if from_the_library(declaration) => {
                place_of_the_call.get_or_insert(kept_lines.len());
            }
            Some(declaration) if declaration.is_only_for_the_tests => {}
            Some(_) if line.starts_with("#[path = ") => {}
            _ => kept_lines.push(line.to_owned()),
        }
    }

    // What `main.rs` calls, itself or by the modules that stay with it.
    let mut code = without_comments(&kept_lines.join("\n"));
    for (name, text) in modules {
        if !library.contains(name) {
            code.push_str(&without_comments(text));
        }
    }
    let called: Vec<&str> =
        library.iter().map(String::as_str).filter(|name| is_called(&code, name)).collect();
    if let Some(place) = place_of_the_call.filter(|_| !called.is_empty()) {
        if kept_lines.get(place).is_some_and(|line| !line.is_empty()) {
            kept_lines.insert(place, String::new());
        }
        kept_lines.insert(place, call_of(library_name, &called));
        if place > 0 && !kept_lines[place - 1].is_empty() {
            kept_lines.insert(place, String::new());
        }
    }
    with_its_files_beside(&(kept_lines.join("\n").trim_end().to_owned() + "\n"))
}

/// The library of a package, as a program names it. `fee-of` has a function `fee_of`, that a program may import under this name: `::fee_of`
/// is always the library.
fn library_name_of(package: &str, modules: &Modules) -> String {
    let name = package.replace('-', "_");
    let is_in = |text: &String| words_of(&without_comments(text)).any(|word| word == name);
    let is_ambiguous = modules.contains_key(&name) || modules.values().any(is_in);
    if is_ambiguous { format!("::{name}") } else { name }
}

fn words_of(code: &str) -> impl Iterator<Item = &str> {
    code.split(|character: char| !character.is_alphanumeric() && character != '_')
}

/// `use send_file::{on_screen, transfer};`, on lines of the width that `cargo fmt` gives them.
pub fn call_of(library: &str, modules: &[&str]) -> String {
    if let [module] = modules {
        return format!("use {library}::{module};");
    }
    let on_a_line = format!("use {library}::{{{}}};", modules.join(", "));
    if on_a_line.len() + "}".len() < LINE_WIDTH {
        return on_a_line;
    }
    let mut lines = vec![format!("use {library}::{{")];
    let mut last_line = "   ".to_owned();
    for module in modules {
        if last_line.len() + module.len() + " ,".len() > LINE_WIDTH {
            lines.push(last_line);
            last_line = String::from("   ");
        }
        last_line = [&last_line, " ", module, ","].concat();
    }
    lines.extend([last_line, "};".to_owned()]);
    lines.join("\n")
}

/// The files that a program holds, `include_str!("page.html")`, are beside it in `src`.
fn with_its_files_beside(text: &str) -> String {
    let mut changed = text.to_owned();
    for path in included_in(text) {
        let name = path.rsplit('/').next().unwrap_or(&path);
        changed = changed.replace(&format!("!(\"{path}\")"), &format!("!(\"{name}\")"));
    }
    changed
}

/// The files that a program takes in itself, as it names them.
pub fn included_in(text: &str) -> Vec<String> {
    let mut paths = vec![];
    for call in ["include_str!(\"", "include_bytes!(\""] {
        for rest in text.split(call).skip(1) {
            if let Some((path, _)) = rest.split_once('"') {
                paths.push(path.to_owned());
            }
        }
    }
    paths
}
