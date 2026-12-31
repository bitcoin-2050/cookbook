use std::path::PathBuf;

use bitcoin2050_p2p::message::ServiceFlags;
use bitcoin2050_primitives::Block;

use super::*;
use crate::test_node::{Node, on_another_branch, sample};
use crate::watch::catch_up;

/// An archive, and the node that it calls. The folder is removed at the end.
struct Shelf {
    folder: PathBuf,
    node: Node,
}

impl Shelf {
    /// The archive starts when the chain has these blocks.
    fn new(test: &str, blocks: &[Block]) -> Self {
        let folder =
            std::env::temp_dir().join(format!("archive-new-blocks-{}-{test}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let shelf = Self { folder, node: Node::with(blocks, ServiceFlags::NETWORK) };
        assert_eq!(shelf.lines(blocks).unwrap(), Vec::<String>::new());
        shelf
    }

    /// What the program says when it starts again, and the node has this chain.
    fn lines(&self, chain: &[Block]) -> Result<Vec<String>, String> {
        self.node.has(chain);
        let archive = self.archive();
        let mut watcher = watcher_in(&self.folder, Network::Regtest, &archive).unwrap();
        let mut lines = Vec::new();
        let caught_up = catch_up(&mut self.node.call(), &mut watcher, PATIENCE, |news| {
            lines.push(keep_news(&archive, news)?);
            Ok(())
        });
        caught_up.map(|()| lines).map_err(|error| error.to_string())
    }

    fn archive(&self) -> Archive {
        Archive::in_folder(&self.folder)
    }

    fn check(&self) -> Result<Option<(u32, usize)>, String> {
        self.archive().check().map_err(|error| error.to_string())
    }

    fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn passing_every_new_block_is_kept_and_smaller() {
    let blocks = sample();
    let shelf = Shelf::new("passing", &blocks[..113]);
    let lines = shelf.lines(&blocks[..115]).unwrap();
    let expected = ["113.block: 832 bytes instead of 1066", "114.block: 767 bytes instead of 923"];
    assert_eq!(lines, expected);
    assert_eq!(shelf.check(), Ok(Some((113, 2))));
    assert_eq!(shelf.archive().read(114).unwrap(), blocks[114]);
}

#[test]
fn passing_blocks_that_came_while_the_program_was_off_are_kept() {
    let blocks = sample();
    let shelf = Shelf::new("off", &blocks[..50]);
    assert_eq!(shelf.lines(&blocks[..52]).unwrap().len(), 2);
    assert_eq!(shelf.lines(&blocks[..100]).unwrap().len(), 48);
    assert_eq!(shelf.check(), Ok(Some((50, 50))));
}

#[test]
fn breaking_a_hole_and_a_damaged_file_are_named() {
    let blocks = sample();
    let shelf = Shelf::new("hole", &blocks[..50]);
    shelf.lines(&blocks[..60]).unwrap();
    fs::remove_file(shelf.file("53.block")).unwrap();
    fs::remove_file(shelf.file("54.block")).unwrap();
    let mut damaged = fs::read(shelf.file("57.block")).unwrap();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 1;
    fs::write(shelf.file("57.block"), damaged).unwrap();
    fs::remove_file(shelf.file("58.block")).unwrap();
    let faults = shelf.check().unwrap_err();
    let faults: Vec<&str> = faults.lines().collect();
    assert_eq!(faults[0], "the blocks 53 to 54 are missing");
    assert!(faults[1].contains("57.block: "), "{}", faults[1]);
    assert_eq!(faults[2..], ["block 58 is missing"]);
}

#[test]
fn breaking_a_block_that_is_not_there_is_told_with_those_that_are() {
    let blocks = sample();
    let shelf = Shelf::new("not-there", &blocks[..50]);
    let folder = shelf.folder.display();
    assert_eq!(shelf.archive().read(999), Err(format!("{folder}: there is no block yet")));
    shelf.lines(&blocks[..55]).unwrap();
    let expected = format!("{folder}: there is no block 999, they go from 50 to 54");
    assert_eq!(shelf.archive().read(999), Err(expected));
}

#[test]
fn breaking_a_block_in_the_place_of_another_is_seen() {
    let blocks = sample();
    let shelf = Shelf::new("place", &blocks[..50]);
    shelf.lines(&blocks[..55]).unwrap();
    fs::copy(shelf.file("50.block"), shelf.file("52.block")).unwrap();
    let faults = shelf.check().unwrap_err();
    let expected =
        "block 52 does not follow the one before\nblock 53 does not follow the one before";
    assert_eq!(faults, expected);
}

/// The disk is full, or not ours to write: nothing is skipped, and the block comes again at the next call.
#[cfg(unix)]
#[test]
fn breaking_a_block_that_the_disk_refuses_is_kept_later() {
    use std::os::unix::fs::PermissionsExt;
    let blocks = sample();
    let shelf = Shelf::new("disk", &blocks[..50]);
    let mode = |mode| fs::set_permissions(&shelf.folder, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let refusal = shelf.lines(&blocks[..52]).unwrap_err();
    mode(0o755);
    assert!(refusal.contains("50.block: "), "{refusal}");
    assert_eq!(shelf.lines(&blocks[..52]).unwrap().len(), 2);
    assert_eq!(shelf.check(), Ok(Some((50, 2))));
}

/// `headers.dat` was damaged, and the program says to delete it. The archive began again at the last block, and had a hole.
#[test]
fn breaking_headers_that_were_deleted_make_no_hole() {
    let blocks = sample();
    let shelf = Shelf::new("deleted", &blocks[..50]);
    shelf.lines(&blocks[..70]).unwrap();
    fs::remove_file(shelf.file("headers.dat")).unwrap();
    shelf.lines(&blocks[..90]).unwrap();
    assert_eq!(shelf.check(), Ok(Some((50, 40))));
    // The last blocks went away with a disk, and the headers did not.
    for height in 80..90 {
        fs::remove_file(shelf.file(&format!("{height}.block"))).unwrap();
    }
    shelf.lines(&blocks[..100]).unwrap();
    assert_eq!(shelf.check(), Ok(Some((50, 50))));
}

#[test]
fn neutral_nothing_new_writes_nothing() {
    let blocks = sample();
    let shelf = Shelf::new("neutral", &blocks[..50]);
    assert_eq!(shelf.check(), Ok(None));
    shelf.lines(&blocks[..53]).unwrap();
    let written = |name| fs::metadata(shelf.file(name)).unwrap().modified().unwrap();
    let before = ["50.block", "52.block"].map(written);
    assert_eq!(shelf.lines(&blocks[..53]).unwrap(), Vec::<String>::new());
    assert_eq!(["50.block", "52.block"].map(written), before);
}

/// The power went off while block 52 was written. The next start takes the half away, and nothing else.
#[test]
fn neutral_half_a_block_that_a_power_cut_left_goes_away() {
    let blocks = sample();
    let shelf = Shelf::new("half", &blocks[..50]);
    shelf.lines(&blocks[..52]).unwrap();
    for name in ["52.block.0f3c5a7e9b1d2468.unfinished", "notes.unfinished"] {
        fs::write(shelf.file(name), "half").unwrap();
    }
    remove_leftovers(&shelf.folder).unwrap();
    assert!(!shelf.file("52.block.0f3c5a7e9b1d2468.unfinished").exists());
    assert!(shelf.file("notes.unfinished").exists());
    assert_eq!(shelf.check(), Ok(Some((50, 2))));
}

#[test]
fn inverse_a_block_is_given_back_as_it_came() {
    let blocks = sample();
    let shelf = Shelf::new("inverse", &blocks[..113]);
    shelf.lines(&blocks[..115]).unwrap();
    let (folder, file) = (shelf.folder.to_string_lossy(), shelf.file("113.raw"));
    let words = ["read", &folder, "113", file.to_str().unwrap()];
    run(&words).unwrap();
    let expected = include_str!("../../sample/blocks.hex").lines().nth(113).unwrap();
    assert_eq!(bitcoin2050_primitives::hex::encode(&fs::read(&file).unwrap()), expected);
    // A second time, the file is there: it is not written over.
    assert!(run(&words).unwrap_err().to_string().contains("113.raw: "));
}

#[test]
fn derived_a_branch_that_wins_takes_the_place_of_the_one_that_lost() {
    let blocks = sample();
    let shelf = Shelf::new("branch", &blocks[..50]);
    shelf.lines(&blocks[..55]).unwrap();
    let mut branch = blocks[..53].to_vec();
    for block in &blocks[53..57] {
        let parent = branch.last().unwrap().block_hash();
        branch.push(on_another_branch(block, parent));
    }
    let lines = shelf.lines(&branch).unwrap();
    assert_eq!((lines[0].as_str(), lines.len()), ("another branch follows block 52", 5));
    assert_eq!(shelf.check(), Ok(Some((50, 7))));
    assert_eq!(shelf.archive().read(54).unwrap(), branch[54]);
}

#[test]
fn derived_a_node_without_the_old_blocks_does_not_make_a_hole() {
    let shelf = Shelf::new("old", &sample()[..1]);
    let refusal = keep_news(&shelf.archive(), News::TooOld { up_to: 212 }).unwrap_err();
    let expected = "this node no longer has the blocks up to 212: call one that keeps them all";
    assert_eq!(refusal.to_string(), expected);
}
