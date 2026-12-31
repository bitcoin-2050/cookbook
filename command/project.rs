//! Makes a project of a program of the book: its files, its crates, its page.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;

use crate::book::{Book, Recipe, part_at};
use crate::crates::{Dependency, UNDER_THE_AGPL, crates_of};
use crate::readme::{
    ADDED_FOR_TESTS, ToCallIt, commands_of, links_of, readme_of, title_of_the_steps,
};
use crate::shell::{names_in, reads_the_folder_of};
use crate::sources::{
    Sources, call_of, included_in, is_called, joined, sources_of, without_comments,
};

const OLDEST_RUST: &str = "1.89";
/// What the commands of the pages read, in the book and in a project.
const SAMPLES: &str = "sample";
/// The end of the manifest of a project that is built by itself.
const PROFILE: &str = "
# `cargo run` without `--release`: the crates that compute are fast all the same.
[profile.dev.package.\"*\"]
opt-level = 3
";

pub struct Project {
    pub name: String,
    /// Every file, under its name in the project, with `/` between the folders.
    pub files: BTreeMap<String, Vec<u8>>,
    /// The line of another program that calls this one.
    pub call: String,
    /// The modules that this line leaves out. What the others take and give back may come from them.
    pub other_modules: Vec<String>,
    /// The crates that the code of the page names, for whoever writes it in a program of theirs.
    pub crates_of_the_caller: Vec<Dependency>,
    pub crates_under_the_agpl: Vec<String>,
    /// The page has its reader call it from their tests, and from nowhere else.
    pub is_for_tests: bool,
    pub needs_a_c_compiler: bool,
    /// Where its page says how to call it.
    pub title_of_the_steps: String,
}

impl Project {
    pub fn of(book: &Book, recipe: &Recipe) -> Self {
        let sources = sources_of(book, &recipe.main, &recipe.name);
        let crates = crates_of(book, &recipe.page, sources.files.values());
        let others = other_files_of(book, recipe, &sources);
        let mut places = sources.places.clone();
        places.extend(others.iter().map(|(name, place)| (name.clone(), place.clone())));
        let needs_a_c_compiler = crates.iter().any(Dependency::has_a_part_in_c);
        let steps = steps_of(book, recipe);
        let shown = shown_modules(recipe, &steps, &sources.library);
        let is_for_tests = steps.contains(ADDED_FOR_TESTS);
        let mut call = call_of(&sources.library_name, &shown);
        if is_for_tests {
            call.insert_str(0, "#[cfg(test)]\n");
        }
        let is_shown = |name: &&String| shown.contains(&name.as_str());
        let other_modules: Vec<String> =
            sources.library.iter().filter(|name| !is_shown(name)).cloned().collect();
        let code = code_of_the_caller(&steps, &book.text(&recipe.main));
        let modules = shown.iter().filter_map(|name| sources.files.get(&format!("{name}.rs")));
        let given: Vec<String> = modules.flat_map(|text| crates_of_the_parameters(text)).collect();
        let is_for_the_caller = |one: &&Dependency| {
            one.is_named_in(&code) || given.iter().any(|name| name.replace('_', "-") == one.name)
        };
        let crates_of_the_caller: Vec<Dependency> =
            crates.iter().filter(is_for_the_caller).cloned().collect();
        let to_call_it = ToCallIt {
            line: &call,
            other_modules: &other_modules,
            crates: &crates_of_the_caller,
            is_for_tests,
        };
        let readme = readme_of(book, recipe, &places, &to_call_it, needs_a_c_compiler);
        let title = title_of_the_steps(&recipe.section, &recipe.name);
        let manifest = manifest_of(&recipe.name, &crates);
        let names = crates.into_iter().map(|dependency| dependency.name);
        Self {
            name: recipe.name.clone(),
            files: files_of(book, &sources, &others, readme, manifest),
            call,
            other_modules,
            crates_of_the_caller,
            needs_a_c_compiler,
            title_of_the_steps: title.unwrap_or("In your project").to_owned(),
            is_for_tests,
            crates_under_the_agpl: names
                .filter(|name| UNDER_THE_AGPL.contains(&name.as_str()))
                .collect(),
        }
    }

    /// For a project under a folder where cargo builds other programs together: it is built alone.
    pub fn stand_apart(&mut self) {
        let manifest = self.files.entry("Cargo.toml".to_owned()).or_default();
        manifest.extend(b"\n# Apart from the programs of the folder above.\n[workspace]\n");
    }

    /// For a project that another one calls: cargo reads the profiles of the caller, and warns of any other at each command.
    pub fn follow_its_caller(&mut self) {
        let manifest = self.files.entry("Cargo.toml".to_owned()).or_default();
        if let Some(start) =
            manifest.windows(PROFILE.len()).position(|part| part == PROFILE.as_bytes())
        {
            manifest.truncate(start);
        }
    }

    /// Writes the project in a new folder. One that is there already is somebody's work, and is left as it is.
    pub fn write_in(&self, folder: &Path) -> Result<(), Box<dyn Error>> {
        let shown = folder.display();
        if folder.as_os_str().is_empty() {
            // `"$name"` in a script where this variable is not set.
            let example = format!("`cookbook take {} my-{}`", self.name, self.name);
            return Err(format!("the folder has no name: give one, as in {example}").into());
        }
        let above = folder.parent().filter(|above| !above.as_os_str().is_empty());
        if let Some(above) = above {
            fs::create_dir_all(above).map_err(|error| format!("{}: {error}", above.display()))?;
        }
        fs::create_dir(folder).map_err(|error| match error.kind() {
            std::io::ErrorKind::AlreadyExists => format!(
                "{shown} is there already: give another name, as in `cookbook take {} my-{}`",
                self.name, self.name
            ),
            _ => format!("{shown}: {error}"),
        })?;
        for (name, bytes) in &self.files {
            let file = folder.join(name);
            write_in_its_folder(&file, bytes).map_err(|error| {
                format!("{}: {error}. {shown} is not whole: erase it", file.display())
            })?;
        }
        Ok(())
    }
}

/// Writes a file, and its folder when it is not there. A script may run, as it does in the book.
pub fn write_in_its_folder(file: &Path, bytes: &[u8]) -> io::Result<()> {
    file.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs::write(file, bytes)?;
    #[cfg(unix)]
    if bytes.starts_with(b"#!") {
        use std::os::unix::fs::PermissionsExt as _;

        const FOR_THOSE_WHO_READ_IT: u32 = 0o111;
        let mut rights = fs::metadata(file)?.permissions();
        rights.set_mode(rights.mode() | FOR_THOSE_WHO_READ_IT);
        fs::set_permissions(file, rights)?;
    }
    Ok(())
}

/// The section of a program, with the parts of its page that its steps send to: "follow [these steps](#…)".
fn steps_of(book: &Book, recipe: &Recipe) -> String {
    let page = book.text(&format!("{}/README.md", recipe.page));
    let by_hand = |section: &str| {
        let after = section.split_once("cookbook add ").map_or(section, |(_, steps)| steps);
        after.split("\n### Good to know").next().unwrap_or_default().to_owned()
    };
    let steps = by_hand(&recipe.section);
    let places = links_of(&steps).filter_map(|target| target.strip_prefix('#'));
    let elsewhere = places.filter_map(|place| Some(by_hand(&part_at(&page, place)?)));
    [recipe.section.clone()].into_iter().chain(elsewhere).collect::<Vec<_>>().join("\n")
}

/// The crates whose types a caller has to make, since a public function takes them: `level: CompressionLevel`.
fn crates_of_the_parameters(module: &str) -> Vec<String> {
    let code = without_comments(module);
    let names_in = |text: &str| -> Vec<String> {
        let words = text.split(|character: char| !character.is_alphanumeric() && character != '_');
        words.filter(|word| !word.is_empty()).map(str::to_owned).collect()
    };
    let functions = code.split("pub fn ").skip(1);
    let parameters = functions.filter_map(|function| function.split(['{', ';']).next());
    let parameters = parameters.map(|signature| signature.split(" -> ").next().unwrap_or_default());
    let taken: Vec<String> = parameters.flat_map(names_in).collect();
    let imports = code.split("\nuse ").skip(1).filter_map(|rest| rest.split(';').next());
    let imports = imports.map(names_in).filter(|names| {
        let mut types = names.iter().skip(1).filter(|name| name.starts_with(char::is_uppercase));
        types.any(|name| taken.contains(name))
    });
    imports.filter_map(|names| names.into_iter().next()).collect()
}

/// What the page has its reader write in a file of theirs: the pieces of `main.rs`, and the lines for the top of the file. The others are
/// those of the modules, that come with the program.
fn code_of_the_caller(steps: &str, main: &str) -> String {
    let lines_of =
        |text: &str| -> Vec<String> { text.lines().map(|line| line.trim().to_owned()).collect() };
    let main = lines_of(main);
    let blocks = steps.split("\n```rust").skip(1);
    let is_theirs = |block: &&str| {
        let (mark, code) = block.split_once('\n').unwrap_or_default();
        let code = lines_of(code);
        mark.contains("ignore") || main.windows(code.len().max(1)).any(|lines| lines == code)
    };
    let blocks = blocks.filter_map(|block| block.split("\n```").next()).filter(is_theirs);
    let in_a_sentence = steps.split("`use ").skip(1);
    let in_a_sentence = in_a_sentence.filter_map(|rest| rest.split('`').next());
    blocks.chain(in_a_sentence).collect::<Vec<_>>().join("\n")
}

/// The modules that the code of the page calls. The others serve these, and would only stand in the way of somebody's own: many
/// programs have a module `command`.
fn shown_modules<'library>(
    recipe: &Recipe,
    steps: &str,
    library: &'library [String],
) -> Vec<&'library str> {
    let blocks = steps.split("```rust").skip(1).filter_map(|block| block.split("```").next());
    let calls = blocks.flat_map(|block| {
        // What a file of the book takes from another one is not for the reader to write. What their own test takes is.
        let is_a_test = block.starts_with(",ignore") && block.contains("#[test]");
        let is_theirs = move |line: &&str| {
            !line.starts_with("mod ") && (is_a_test || !line.contains("crate::"))
        };
        block.lines().filter(is_theirs)
    });
    // In a sentence too: then `use plan::milestones;`.
    let in_a_sentence = recipe.section.split("`use ").skip(1);
    let in_a_sentence = in_a_sentence.filter_map(|rest| rest.split('`').next());
    let code = calls.chain(in_a_sentence).collect::<Vec<_>>().join("\n");
    let all = library.iter().map(String::as_str);
    let called: Vec<&str> = all.clone().filter(|name| is_called(&code, name)).collect();
    if !called.is_empty() {
        return called;
    }
    // A page that only shows a piece of the code names the files to copy. The attacker of a demonstration is none of them.
    let is_a_file_of_the_page = |name: &&str| recipe.section.contains(&format!("[{name}.rs]("));
    let copied: Vec<&str> = all.clone().filter(is_a_file_of_the_page).collect();
    if copied.is_empty() { all.collect() } else { copied }
}

/// All that a project holds. `others` says where each file of the book that is no code goes.
pub fn files_of(
    book: &Book,
    sources: &Sources,
    others: &BTreeMap<String, String>,
    readme: String,
    manifest: String,
) -> BTreeMap<String, Vec<u8>> {
    let mut files: BTreeMap<String, Vec<u8>> =
        others.iter().map(|(name, place)| (place.clone(), book.bytes(name).to_vec())).collect();
    // A deed that the code holds and that a command reads has two places.
    for (name, place) in held_by_the_code(book, sources) {
        files.insert(place, book.bytes(&name).to_vec());
    }
    for (name, text) in &sources.files {
        files.insert(format!("src/{name}"), text.clone().into_bytes());
    }
    for name in ["LICENSE", "NOTICE"] {
        files.insert(name.to_owned(), book.bytes(name).to_vec());
    }
    files.insert("README.md".to_owned(), readme.into_bytes());
    files.insert("Cargo.toml".to_owned(), manifest.into_bytes());
    files.insert(".gitignore".to_owned(), b"/target\n".to_vec());
    files
}

/// What a program needs beside its code: a page to serve, a file for nginx, a list to try it with. Each has its name in the book,
/// and its place in the project.
pub fn other_files_of(book: &Book, recipe: &Recipe, sources: &Sources) -> BTreeMap<String, String> {
    let mut places = BTreeMap::new();
    let folder = format!("{}/{}", recipe.page, recipe.name);
    let commands = commands_of(&recipe.section);
    let linked = links_of(&recipe.section).map(|target| joined(&recipe.page, target));
    let linked: Vec<String> = linked.filter(|name| book.has(name)).collect();
    let named = book.files_in(&folder).into_iter().map(str::to_owned).chain(linked);
    for name in named {
        // What the page does not name is for the tests.
        let file_name = name.rsplit('/').next().unwrap_or(&name);
        let is_named = recipe.section.contains(file_name) || reads_the_folder_of(&commands, &name);
        if is_named && !["README.md", ".rs", ".toml"].iter().any(|end| name.ends_with(end)) {
            // What a command of the page reads is a sample. The rest keeps its name: `nginx/live-page.conf`.
            let beside = name.strip_prefix(&format!("{folder}/")).or_else(|| after_shared(&name));
            let beside = beside.map_or_else(|| name.clone(), str::to_owned);
            let is_a_sample = commands.contains(&name)
                && !name.starts_with("sample/")
                && !beside.starts_with("sample/");
            places.insert(name, if is_a_sample { format!("sample/{beside}") } else { beside });
        }
    }
    let reads_them_all = reads_all_the_samples(&recipe.section);
    for file in book.files_in(SAMPLES) {
        let is_named = recipe.section.contains(file) || is_in_a_named_folder(file, &recipe.section);
        if reads_them_all || is_named {
            places.insert(file.to_owned(), file.to_owned());
        }
    }
    for (name, place) in held_by_the_code(book, sources) {
        let is_read = commands.contains(&name) || reads_the_folder_of(&commands, &name);
        if !is_read {
            places.insert(name, place); // where the code looks for it, and nowhere else
        }
    }
    places
}

/// The files that the code takes in itself, `include_str!("page.html")`: they are beside it.
pub fn held_by_the_code(book: &Book, sources: &Sources) -> BTreeMap<String, String> {
    let mut places = BTreeMap::new();
    for source in sources.places.keys() {
        for path in included_in(&book.text(source)) {
            let name = joined(source.rsplit_once('/').map_or("", |(folder, _)| folder), &path);
            let file_name = path.rsplit('/').next().unwrap_or(&path);
            places.insert(name.clone(), format!("src/{file_name}"));
        }
    }
    places
}

/// Whether a command names the whole folder: `serve-pages sample`.
fn reads_all_the_samples(section: &str) -> bool {
    let commands = section.split("```sh\n").skip(1).filter_map(|rest| rest.split("\n```").next());
    let mut words = commands.flat_map(names_in);
    words.any(|word| word.trim_start_matches("./").trim_end_matches('/') == SAMPLES)
}

/// `sample/blocks/blk00000.dat`, for a page that says `sample/blocks`.
fn is_in_a_named_folder(file: &str, section: &str) -> bool {
    let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut after = section.split(folder).skip(1);
    folder.contains('/') && after.any(|rest| !rest.starts_with(['.', '-']))
}

/// `zstd/shared/nginx/my-program.conf` is `nginx/my-program.conf` in a project.
fn after_shared(name: &str) -> Option<&str> {
    name.split_once("/shared/").map(|(_, beside)| beside)
}

fn manifest_of(name: &str, crates: &[Dependency]) -> String {
    let (for_windows, for_all): (Vec<&Dependency>, Vec<&Dependency>) =
        crates.iter().partition(|dependency| dependency.is_for_windows_alone());
    let lines_of = |crates: Vec<&Dependency>| -> String {
        crates.into_iter().map(Dependency::line).collect::<Vec<_>>().join("\n")
    };
    let for_windows = lines_of(for_windows);
    let for_windows = if for_windows.is_empty() {
        for_windows
    } else {
        format!("\n[target.'cfg(windows)'.dependencies]\n{for_windows}\n")
    };
    format!(
        "[package]
name = \"{name}\"
version = \"0.1.0\"
edition = \"2024\"
rust-version = \"{OLDEST_RUST}\"
publish = false

[dependencies]
{}
{for_windows}{PROFILE}",
        lines_of(for_all)
    )
}
