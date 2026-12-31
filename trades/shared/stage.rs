//! A folder that goes away at the end, for the demonstrations and the tests.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs;
use std::path::{Path, PathBuf};

pub struct Stage(PathBuf);

impl Stage {
    pub fn new(program: &str) -> Result<Self, String> {
        let number = getrandom::u64().map_err(|error| error.to_string())?;
        let folder = std::env::temp_dir().join(format!("{program}-{number:016x}"));
        fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        Ok(Self(folder))
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }

    pub fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// A file of the demonstration, in the folders that its name says.
    pub fn put(&self, name: &str, content: impl AsRef<[u8]>) -> Result<PathBuf, String> {
        let path = self.at(name);
        let folder = path.parent().unwrap_or(&self.0);
        let written = fs::create_dir_all(folder).and_then(|()| fs::write(&path, content));
        written.map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(path)
    }

    /// The same for a secret, that its owner alone may read: open to all, it would be refused.
    pub fn put_secret(&self, name: &str, content: impl AsRef<[u8]>) -> Result<PathBuf, String> {
        let path = self.put(name, content)?;
        #[cfg(unix)]
        {
            let closed = std::os::unix::fs::PermissionsExt::from_mode(0o600);
            let done = fs::set_permissions(&path, closed);
            done.map_err(|error| format!("{}: {error}", path.display()))?;
        }
        Ok(path)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok(); // what is left of a demonstration is worth nothing
    }
}
