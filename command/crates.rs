//! The crates that a program uses, as the `Cargo.toml` of a project says them.

use std::collections::BTreeSet;

use crate::book::Book;
use crate::sources::{is_called, without_comments};

/// These ask something of the program that uses them, and it is said before anybody builds on them.
pub const UNDER_THE_AGPL: &[&str] = &[
    "bitcoin2050-block-template",
    "bitcoin2050-consensus",
    "bitcoin2050-script",
    "bitcoin2050-snapshot",
    "bitcoin2050-swiftsync",
    "bitcoin2050-utxo-store",
    "bitcoin2050-validation",
];

/// These build a library in C, that of the curve of Bitcoin's keys.
const WITH_A_PART_IN_C: &[&str] = &[
    "bitcoin2050-block-template",
    "bitcoin2050-p2p",
    "bitcoin2050-script",
    "bitcoin2050-snapshot",
    "bitcoin2050-swiftsync",
    "bitcoin2050-validation",
];

/// This one tells a file by its number, on Windows alone. Elsewhere it is empty, and cargo warns of a crate that serves for nothing.
const FOR_WINDOWS_ALONE: &str = "winapi-util";

/// Where a page declares what all its programs may use, and what they need on Windows alone.
const TABLES_OF_A_PAGE: [&str; 2] = ["[dependencies]", "[target.'cfg(windows)'.dependencies]"];

/// The feature that brings the same library to a crate that does without.
const FEATURE_WITH_A_PART_IN_C: &str = "spent-coins";

/// A page asks once for what any of its programs needs. A program takes a feature when its code has one of these names.
const NAMES_OF_A_FEATURE: &[(&str, &[&str])] = &[
    ("adaptor", &["adaptor::"]),
    ("derivation", &["derivation::"]),
    ("frost", &["frost::"]),
    ("musig2", &["musig2::"]),
    ("raw_value", &["RawValue"]),
    (FEATURE_WITH_A_PART_IN_C, &["SpentCoin", "decode_spent_coins", "UndoReader", "undo_reader"]),
];

/// A crate, its version, and the features that the book asks of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    version: String,
    has_default_features: bool,
    features: BTreeSet<String>,
}

/// The crates of a page that these files use.
pub fn crates_of<'text>(
    book: &Book,
    page: &str,
    sources: impl Iterator<Item = &'text String>,
) -> Vec<Dependency> {
    let code: String = sources.map(|text| without_comments(text)).collect();
    let of_the_book = dependencies_in(&book.text("Cargo.toml"), "[workspace.dependencies]");
    let mut crates = vec![];
    for mut own in dependencies_of(book, page) {
        own.features.retain(|feature| is_asked_by(&code, feature));
        if !own.is_named_in(&code) {
            continue;
        }
        let shared = of_the_book.iter().find(|shared| shared.name == own.name);
        crates.push(match shared {
            Some(shared) if own.version.is_empty() => shared.with(&own.features),
            _ => own,
        });
    }
    crates
}

/// Whether this code has one of the names that a feature brings; a feature without a list is asked by every program.
fn is_asked_by(code: &str, feature: &str) -> bool {
    let its_names = NAMES_OF_A_FEATURE.iter().find(|(name, _)| *name == feature);
    its_names.is_none_or(|(_, names)| names.iter().any(|name| code.contains(name)))
}

/// The crates that a page declares, for all its programs.
fn dependencies_of(book: &Book, page: &str) -> Vec<Dependency> {
    let manifest = book.text(&format!("{page}/Cargo.toml"));
    TABLES_OF_A_PAGE.iter().flat_map(|table| dependencies_in(&manifest, table)).collect()
}

fn dependencies_in(manifest: &str, table: &str) -> Vec<Dependency> {
    lines_in(manifest, table).iter().map(|line| Dependency::parse(line)).collect()
}

fn lines_in(manifest: &str, table: &str) -> Vec<String> {
    let after_the_table = manifest.lines().skip_while(|line| *line != table).skip(1);
    let lines = after_the_table.take_while(|line| !line.starts_with('['));
    lines.filter(|line| line.contains('=') && !line.starts_with('#')).map(str::to_owned).collect()
}

impl Dependency {
    /// Reads `name = "1"`, `name = { version = "1", features = ["a"] }` or `name.workspace = true`, the three forms of the book.
    fn parse(line: &str) -> Self {
        let (name, value) = line.split_once('=').unwrap_or((line, ""));
        let value = value.trim();
        let version = match value.strip_prefix('"') {
            Some(version) => version.trim_end_matches('"').to_owned(),
            None => between(value, "version = \"", "\"").to_owned(),
        };
        let features = between(value, "features = [\"", "\"]").split("\", \"");
        Self {
            name: name.trim().trim_end_matches(".workspace").to_owned(),
            version,
            has_default_features: !value.contains("default-features = false"),
            features: features.filter(|name| !name.is_empty()).map(str::to_owned).collect(),
        }
    }

    fn with(&self, more_features: &BTreeSet<String>) -> Self {
        let mut dependency = self.clone();
        dependency.features.extend(more_features.iter().cloned());
        dependency
    }

    pub fn has_a_part_in_c(&self) -> bool {
        WITH_A_PART_IN_C.contains(&self.name.as_str())
            || self.features.contains(FEATURE_WITH_A_PART_IN_C)
    }

    pub fn is_for_windows_alone(&self) -> bool {
        self.name == FOR_WINDOWS_ALONE
    }

    /// Whether this code names it: `use bitcoin2050_zstd::CompressionLevel;`.
    pub fn is_named_in(&self, code: &str) -> bool {
        is_called(code, &self.name.replace('-', "_"))
    }

    /// The command that adds it by hand, after `cargo add `.
    pub fn for_cargo_add(&self) -> String {
        let mut words = vec![self.name.clone()];
        if !self.has_default_features {
            words.push("--no-default-features".to_owned());
        }
        if !self.features.is_empty() {
            let features: Vec<&str> = self.features.iter().map(String::as_str).collect();
            words.push(format!("--features {}", features.join(",")));
        }
        words.join(" ")
    }

    pub fn line(&self) -> String {
        if self.has_default_features && self.features.is_empty() {
            return format!("{} = \"{}\"", self.name, self.version);
        }
        let mut fields = vec![format!("version = \"{}\"", self.version)];
        if !self.has_default_features {
            fields.push("default-features = false".to_owned());
        }
        if !self.features.is_empty() {
            let features: Vec<String> =
                self.features.iter().map(|name| format!("\"{name}\"")).collect();
            fields.push(format!("features = [{}]", features.join(", ")));
        }
        format!("{} = {{ {} }}", self.name, fields.join(", "))
    }
}

fn between<'text>(text: &'text str, start: &str, end: &str) -> &'text str {
    let after = text.split_once(start).map_or("", |(_, after)| after);
    after.split_once(end).map_or("", |(inside, _)| inside)
}
