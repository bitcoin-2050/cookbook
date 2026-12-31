//! For a test that plays hundreds of conversations: several programs share them. Each conversation is a few open files, and a system lets a
//! program have 256 of them, or 1,024.

use std::process::{Command, Stdio};
use std::thread;

/// Tells a program that another one started which share is its own.
const OWN_SHARE: &str = "COOKBOOK_SHARE";

/// Starts the test that calls it again, in `programs` programs at once, and each of them gets the number of its share. `None` in the one that
/// started them, when all of them have passed. Call it once in a test.
pub fn own_share_of(programs: usize) -> Option<usize> {
    if let Ok(share) = std::env::var(OWN_SHARE) {
        return Some(share.parse().expect("another program of ours wrote this number"));
    }
    let own_program = std::env::current_exe().expect("a test knows its own file");
    let this_thread = thread::current();
    let own_test = this_thread.name().expect("the thread of a test has the name of the test");
    let start = |share: usize| {
        let mut program = Command::new(&own_program);
        program.args([own_test, "--exact"]).env(OWN_SHARE, share.to_string());
        program.stdout(Stdio::piped()).spawn().expect("this program starts again")
    };
    let started: Vec<_> = (0..programs).map(start).collect();
    for program in started {
        let ended = program.wait_with_output().expect("a program that we started ends");
        let said = String::from_utf8_lossy(&ended.stdout);
        assert!(ended.status.success() && said.contains("1 passed"), "{said}");
    }
    None
}
