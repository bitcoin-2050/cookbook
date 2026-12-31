//! For the tests of what a page gives in Python.

use std::process::Command;

/// The name of Python on this computer. Without one, the test that asks says so, and ends.
pub fn python() -> Option<&'static str> {
    let is_there = |name: &&str| {
        let answer = Command::new(name).arg("--version").output();
        answer.is_ok_and(|answer| answer.status.success())
    };
    let found = ["python3", "python"].into_iter().find(is_there);
    if found.is_none() {
        eprintln!("no Python here: this program was not tried");
    }
    found
}
