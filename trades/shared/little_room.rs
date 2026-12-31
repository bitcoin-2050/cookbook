//! For the tests: this same test, played again by a program that may write some kilobytes in a file and no more, as on a disk that is full.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::stage::Stage;

const LITTLE_ROOM: &str = "COOKBOOK_WITH_LITTLE_ROOM";
/// More than the limit, whether the shell counts blocks of 512 bytes or of 1,024.
pub const TOO_MUCH_BYTES: usize = 60_000;

/// Whether this is the program with little room: the test goes on then. Otherwise that program has played it, and it was good.
pub fn has_little_room(test: &str) -> bool {
    folder_with_little_room(test, |_| ()).is_some()
}

/// The same, with a folder that was prepared while there was room.
pub fn folder_with_little_room(test: &str, prepare: impl FnOnce(&Path)) -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os(LITTLE_ROOM) {
        return Some(folder.into());
    }
    let stage = Stage::new("little-room").unwrap();
    prepare(stage.folder());
    let limited = "ulimit -f 40; trap '' XFSZ; exec \"$0\" --exact \"$1\"";
    let mut again = Command::new("sh");
    again.args(["-c", limited]).arg(std::env::current_exe().unwrap()).arg(test);
    let played = again.env(LITTLE_ROOM, stage.folder()).output().unwrap();
    let said = String::from_utf8_lossy(&played.stdout);
    assert!(played.status.success() && said.contains("1 passed"), "{said}");
    None
}
