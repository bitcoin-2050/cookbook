//! What the tests of this page share: a folder of their own, and a disk that fails.

#![allow(dead_code, reason = "each recipe takes what it needs")]

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

/// Removed at the end of the test.
pub struct TestFolder(pub PathBuf);

impl TestFolder {
    pub fn new(test: &str) -> Self {
        let name = format!("{}-{}-{test}", env!("CARGO_BIN_NAME"), std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// In a copy of the folder, loses, empties, cuts and changes each file in turn. `open` gives how much the copy still holds, or what the
/// program says: it holds everything, or the program says one of the `ways_out`.
pub fn see_each_damage(
    folder: &Path,
    holds: u64,
    ways_out: &[&str],
    open: impl Fn(&Path) -> Result<u64, String>,
) {
    let copy = TestFolder(folder.with_extension("copy"));
    let files = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name());
    for name in files.filter(|name| name != "LOCK") {
        for damage in ["lost", "empty", "cut", "changed"] {
            fs::create_dir_all(&copy.0).unwrap();
            for entry in fs::read_dir(folder).unwrap() {
                let file = entry.unwrap().path();
                fs::copy(&file, copy.0.join(file.file_name().unwrap())).unwrap();
            }
            let file = copy.0.join(&name);
            let mut bytes = fs::read(&file).unwrap();
            let middle = bytes.len() / 2;
            match damage {
                "lost" => fs::remove_file(&file).unwrap(),
                "empty" => fs::write(&file, b"").unwrap(),
                "cut" => fs::write(&file, &bytes[..middle]).unwrap(),
                _ => {
                    bytes[middle] ^= 1;
                    fs::write(&file, bytes).unwrap();
                }
            }
            match open(&copy.0) {
                Ok(held) => assert_eq!(held, holds, "{} {damage}", name.display()),
                Err(told) => assert!(
                    ways_out.iter().any(|way_out| told.contains(way_out)),
                    "{} {damage}: {told}",
                    name.display()
                ),
            }
            fs::remove_dir_all(&copy.0).unwrap();
        }
    }
}

/// Takes the right to read away from each file of the crate in turn. They are whole: the program gives the words of the system, and never
/// says that something is damaged, nor what to do then.
#[cfg(unix)]
pub fn see_each_file_that_is_closed(folder: &Path, open: impl Fn() -> Result<u64, String>) {
    use std::os::unix::fs::PermissionsExt;

    let mut refusals = 0;
    for entry in fs::read_dir(folder).unwrap() {
        let file = entry.unwrap().path();
        let rights = fs::metadata(&file).unwrap().permissions();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&file).is_ok() {
            return; // the account `root` reads everything
        }
        let opened = open();
        fs::set_permissions(&file, rights).unwrap();
        if let Err(told) = opened {
            assert!(told.contains("Permission denied") && !told.contains("damaged"), "{told}");
            refusals += 1;
        }
    }
    assert!(
        refusals >= 7,
        "{refusals}: those of the crate are LOCK, MANIFEST, SYNCED, the key, and one of each kind"
    );
}

/// What a program leaves when it is killed in its first instants, while it makes the folder.
pub fn leave_a_start_that_was_killed(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    for name in ["LOADING", "LOCK", "OBFUSCATION.new-5b09647ae7306159"] {
        fs::write(folder.join(name), "half").unwrap();
    }
}

/// The disk loses the second half of the steps written last.
pub fn lose_the_last_steps(folder: &Path) {
    let files = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let journals = files.filter(|path| path.to_string_lossy().contains("journal"));
    let journal = journals.max_by_key(|path| fs::metadata(path).unwrap().len()).unwrap();
    let half = fs::metadata(&journal).unwrap().len() / 2;
    OpenOptions::new().write(true).open(&journal).unwrap().set_len(half).unwrap();
}

/// Does something while the system lets nobody add a file to the folder. The crate then fails when it needs its next one, after 20 MB, as on a full disk. Says
/// whether it was done: the account `root` may add one all the same.
#[cfg(unix)]
pub fn while_no_file_can_be_added(folder: &Path, act: impl FnOnce()) -> bool {
    use std::os::unix::fs::PermissionsExt;

    let set_rights = |mode| fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    set_rights(0o500);
    let probe = folder.join("probe");
    let is_closed = fs::write(&probe, b"").is_err();
    if is_closed {
        act();
    }
    set_rights(0o700);
    let _ = fs::remove_file(probe);
    is_closed
}
