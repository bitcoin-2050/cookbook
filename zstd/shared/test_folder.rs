//! For the tests: a folder of its own for each, removed at the end.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::Stdio;

pub struct TestFolder(PathBuf);

impl TestFolder {
    pub fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("cookbook-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// Gives where the file is, as the system writes it: `one\sea.jpg` on Windows for `one/sea.jpg`.
    pub fn write(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.join(name.split('/').collect::<PathBuf>());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    /// What is in the folder itself, in order.
    pub fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Deref for TestFolder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A standard output whose reader has left, as after `head -1`.
pub fn nobody_reads() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.into()
}

/// The words of a refusal, and "accepted" when there is none.
pub fn refusal<Answer>(outcome: Result<Answer, impl ToString>) -> String {
    outcome.err().map_or_else(|| "accepted".to_owned(), |error| error.to_string())
}
