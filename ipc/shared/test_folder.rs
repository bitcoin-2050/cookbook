//! For the tests: a folder where nobody else can write. Ubuntu and some others make new folders open to the group, and these
//! programs refuse, as they must, a socket in such a folder.

use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

pub fn make_folder_of_ours(folder: &Path) {
    DirBuilder::new().recursive(true).mode(0o700).create(folder).unwrap();
}
