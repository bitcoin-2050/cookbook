//! A folder of its own for each test.

use std::fs;
use std::path::PathBuf;

/// Removed at the end of the test.
pub struct TestFolder(pub PathBuf);

impl TestFolder {
    pub fn new(test: &str) -> Self {
        let name = format!("{}-{}-{test}", env!("CARGO_BIN_NAME"), std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
