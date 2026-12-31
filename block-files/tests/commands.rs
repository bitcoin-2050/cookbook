//! A long list whose reader has enough, as `list-chain … | head -1`: that is the end, and no failure. A disk that is full is one.

use std::process::{Command, Output, Stdio};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;
use test_folder::nobody_reads;

const BLOCKS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../sample/blocks");

fn listed(output: Stdio) -> Output {
    let mut list = Command::new(env!("CARGO_BIN_EXE_list-chain"));
    list.args([BLOCKS, "regtest"]).stdout(output).stderr(Stdio::piped());
    list.spawn().unwrap().wait_with_output().unwrap()
}

#[test]
fn neutral_a_reader_who_has_enough_ends_a_long_list_without_a_word() {
    let ended = listed(nobody_reads());
    assert_eq!((ended.status.code(), ended.stderr.as_slice()), (Some(0), &b""[..]));
}

/// The list goes to a file, and its disk is full: half a list that ends well would pass for a whole one.
#[test]
#[cfg(unix)]
fn breaking_a_list_that_the_disk_did_not_take_whole_is_a_failure() {
    let folder = test_folder::TestFolder::new("full-disk");
    let commands = "trap '' XFSZ; ulimit -f 1; exec \"$0\" \"$1\" regtest > list.txt";
    let mut shell = Command::new("sh");
    shell.args(["-c", commands, env!("CARGO_BIN_EXE_list-chain"), BLOCKS]);
    let ended = shell.current_dir(&*folder).output().unwrap();
    assert_eq!(ended.status.code(), Some(1));
    let said = String::from_utf8(ended.stderr).unwrap();
    assert!(said.contains("File too large"), "{said}");
}
