//! Tells when the node has written something new in its files.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct WatchedFiles {
    folder: PathBuf,
    last_look: Vec<(OsString, u64, SystemTime)>,
}

impl WatchedFiles {
    pub fn new(folder: &Path) -> Self {
        Self { folder: folder.to_path_buf(), last_look: Vec::new() }
    }

    /// Whether a file of blocks was written, added or taken away since the last call. The first call says yes.
    pub fn have_changed(&mut self) -> io::Result<bool> {
        let mut look = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            // Asked of the file, and not of the list: under Windows, the list keeps the old size of one that a node has open.
            let metadata = fs::metadata(entry.path())?;
            if metadata.is_file() {
                look.push((entry.file_name(), metadata.len(), metadata.modified()?));
            }
        }
        look.sort();
        let has_changed = look != self.last_look;
        self.last_look = look;
        Ok(has_changed)
    }
}
