//! `release-gate` in a script: the code that it ends with is its answer, whoever reads what it says.

use std::fs;
use std::process::{Command, Stdio};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;
use test_folder::{TestFolder, nobody_reads};

/// The code of `release-gate`, with its words read or not.
fn code_of(folder: &TestFolder, words: &str, output: Stdio) -> Option<i32> {
    let mut gate = Command::new(env!("CARGO_BIN_EXE_release-gate"));
    gate.args(words.split(' ')).current_dir(&**folder).stdout(output).stderr(Stdio::null());
    gate.status().unwrap().code()
}

/// Alice and Bob must agree on what leaves.
fn gate(name: &str) -> TestFolder {
    let folder = TestFolder::new(name);
    for person in ["alice", "bob"] {
        assert_eq!(code_of(&folder, &format!("key {person}"), nobody_reads()), Some(0));
        let key = fs::read(folder.join(format!("{person}.public"))).unwrap();
        folder.write(&format!("gate/{person}.public"), &key);
    }
    folder.write("gate/policy.txt", b"2 of alice bob\n");
    folder.write("order", b"open the valve\n");
    folder
}

/// `release-gate allow … | head -1 && …`: with a 0, what nobody signed would leave.
#[test]
fn breaking_a_no_stays_a_no_when_nobody_reads_it() {
    let folder = gate("a-no");
    assert_eq!(code_of(&folder, "sign alice order valve 1", Stdio::null()), Some(0));
    for words in ["allow gate order valve 1", "allow-once gate order valve 1 to-obey"] {
        assert_eq!(code_of(&folder, words, Stdio::null()), Some(1), "{words}");
        assert_eq!(code_of(&folder, words, nobody_reads()), Some(1), "{words}, and nobody reads");
    }
    assert!(!folder.join("to-obey").exists());
}

#[test]
fn passing_an_order_is_obeyed_once_when_nobody_reads_the_yes() {
    let folder = gate("a-yes");
    for person in ["alice", "bob"] {
        let words = format!("sign {person} order valve 1");
        assert_eq!(code_of(&folder, &words, nobody_reads()), Some(0), "{words}");
    }
    assert_eq!(code_of(&folder, "allow-once gate order valve 1 to-obey", nobody_reads()), Some(0));
    assert_eq!(fs::read(folder.join("to-obey")).unwrap(), b"open the valve\n");
    assert_eq!(code_of(&folder, "allow-once gate order valve 1 again", nobody_reads()), Some(1));
}
