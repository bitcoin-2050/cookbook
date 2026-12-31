//! The script of the page that gives the saved blocks to a new node, with a stand-in for this one. `tools` play it with two true nodes, and ask them what
//! they have.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

const SCRIPT: &str = include_str!("give-back.sh");
/// Keeps the words that it was started with, says something, and ends with an error of its own.
const NODE: &str =
    "#!/bin/sh\nprintf '%s\\n' \"$@\" > words\necho 'Disk space is too low!'\nexit 3\n";

/// The folder of the saved blocks, the one of the new node, and a node that is a script.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let name = format!("give the blocks back {} {name}", std::process::id());
        let place = Self(std::env::temp_dir().join(name));
        for folder in ["saved", "node"] {
            fs::create_dir_all(place.0.join(folder)).unwrap();
        }
        fs::write(place.0.join("program"), NODE).unwrap();
        let rights = fs::Permissions::from_mode(0o700);
        fs::set_permissions(place.0.join("program"), rights).unwrap();
        place
    }

    fn at(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }

    fn save_three_files(&self) {
        for number in 0..3 {
            fs::write(self.at(&format!("saved/blk{number:05}.dat")), "blocks").unwrap();
        }
    }

    fn play(&self) -> Output {
        let script = SCRIPT
            .replace("saved=/mnt/new/rescued", &format!("saved='{}'", self.at("saved")))
            .replace("node=/mnt/new/node", &format!("node='{}'", self.at("node")))
            .replace("program=/usr/local/bin/my-node", &format!("program='{}'", self.at("program")))
            .replace("chain=main", "chain=regtest");
        Command::new("sh").arg("-c").arg(script).current_dir(&self.0).output().unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_the_node_is_given_every_file_and_its_own_words_are_heard() {
    let place = Place::new("passing");
    place.save_three_files();
    let played = place.play();
    assert!(!played.status.success(), "{played:?}");
    assert_eq!(String::from_utf8(played.stdout).unwrap(), "Disk space is too low!\n");
    let words = fs::read_to_string(place.at("words")).unwrap();
    let file = |number: u32| format!("-loadblock={}/blk{number:05}.dat", place.at("saved"));
    let expected = [
        &format!("-datadir={}", place.at("node")),
        "-chain=regtest",
        "-networkactive=0",
        "-listen=0",
        "-daemon=0",
        "-daemonwait=0",
        "-stopafterblockimport",
        &file(0),
        &file(1),
        &file(2),
    ];
    assert_eq!(words.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn breaking_a_folder_without_a_saved_block_starts_no_node() {
    let place = Place::new("breaking");
    let played = place.play();
    assert_eq!(played.status.code(), Some(1));
    let said = format!("{}: no saved blocks are there\n", place.at("saved"));
    assert_eq!(String::from_utf8(played.stdout).unwrap(), said);
    assert!(!place.0.join("words").exists());
}

/// A node says that it has read a file, and may have kept nothing of it: the script removed the only copy.
#[test]
fn neutral_the_saved_blocks_stay_whatever_the_node_says() {
    let place = Place::new("neutral");
    place.save_three_files();
    for node in [NODE.to_owned(), NODE.replace("exit 3", "echo 'Loaded 3 blocks'; exit 0")] {
        fs::write(place.at("program"), node).unwrap();
        place.play();
        place.play(); // again, after a cut
        let left = fs::read_dir(place.at("saved")).unwrap().count();
        assert_eq!(left, 3);
    }
    assert!(!SCRIPT.contains("rm "));
}

#[test]
fn derived_the_page_has_the_script_as_it_is() {
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&format!("```sh\n{}```\n", SCRIPT.replace("\r\n", "\n"))));
}
