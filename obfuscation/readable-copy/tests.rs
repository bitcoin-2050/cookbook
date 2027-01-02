use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::{Duration, SystemTime};

use bitcoin2050_obfuscation::{ObfuscationKey, key_of_contents};
use bitcoin2050_primitives::hex;

use super::*;
use readable::Copied;
use test_folder::{TestFolder, refusal};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

const BLOCKS: &str = include_str!("../../sample/blocks.hex");
const NETWORK: [u8; 4] = [0xfa, 0xbf, 0xb5, 0xda];
const KEY: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// The folder of a node, that wrote these blocks: masked, then `room` zeros that are not.
fn node(name: &str, plain: &[u8], room: usize) -> TestFolder {
    let folder = TestFolder::new(name);
    folder.write("blocks/xor.dat", &KEY);
    write_as_a_node(&folder, plain, room);
    folder
}

fn write_as_a_node(folder: &TestFolder, plain: &[u8], room: usize) {
    let mut masked = key().applied_to_file(plain.to_vec());
    masked.resize(masked.len() + room, 0);
    folder.write("blocks/blk00000.dat", &masked);
}

fn masked(folder: &TestFolder) -> PathBuf {
    folder.join("blocks/blk00000.dat")
}

fn date_of(path: &Path) -> SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

/// As a node does: in the room that the file has, without writing the rest of it again.
fn write_the_second_block(folder: &TestFolder) {
    let start = blocks(1).len();
    let mut file = File::options().write(true).open(masked(folder)).unwrap();
    file.seek(SeekFrom::Start(start as u64)).unwrap();
    file.write_all(&key().applied_to_file(two_blocks())[start..]).unwrap();
}

fn copied(folder: &TestFolder) -> std::io::Result<Option<Copied>> {
    copy_if_new(&masked(folder), &folder.join("copy"), key_of(&folder.join("blocks")).unwrap())
}

fn key() -> ObfuscationKey {
    key_of_contents(Path::new("xor.dat"), &KEY).unwrap()
}

/// The first blocks of the sample, each with its heading.
fn blocks(count: usize) -> Vec<u8> {
    let mut plain = Vec::new();
    for block in BLOCKS.lines().take(count).map(|block| hex::decode(block).unwrap()) {
        plain.extend(NETWORK);
        plain.extend((block.len() as u32).to_le_bytes());
        plain.extend(block);
    }
    plain
}

fn two_blocks() -> Vec<u8> {
    blocks(2)
}

#[test]
fn passing_the_copy_holds_the_blocks_unmasked() {
    let folder = node("readable-passing", &two_blocks(), 0);
    let expected = Copied { blocks: 2, bytes: two_blocks().len() as u64 };
    assert_eq!(copied(&folder).unwrap(), Some(expected));
    assert_eq!(fs::read(folder.join("copy")).unwrap(), two_blocks());
}

#[test]
fn breaking_a_cut_block_is_refused_and_leaves_no_copy() {
    let plain = two_blocks();
    let folder = node("readable-breaking", &plain[..plain.len() - 1], 0);
    let expected = format!("{}: the last block is cut", masked(&folder).display());
    assert_eq!(refusal(copied(&folder)), expected);
    assert_eq!(folder.names(), ["blocks"]);
}

/// It took what followed the damage for the room at the end of the file, and said that all went well.
#[test]
fn breaking_a_file_damaged_in_the_middle_is_told_each_time() {
    let (first, second) = (blocks(1).len(), blocks(2).len());
    // The name of the network, the size of the block, its header, a transaction.
    for place in [0, 5, 8 + 40, 8 + 80 + 20] {
        let mut plain = blocks(4);
        plain[first + place] ^= 1;
        let folder = node(&format!("readable-damaged-{place}"), &plain, 1_000);
        let expected = format!(
            "{}: damaged: {} bytes from byte {first} hold no block. In the copy: 3 others",
            masked(&folder).display(),
            second - first,
        );
        for _night in 0..2 {
            assert_eq!(refusal(copied(&folder)), expected);
        }
        let others = [&plain[..first], &plain[second..]].concat();
        assert!(fs::read(folder.join("copy")).unwrap() == others);
    }
}

/// Every block has the same four bytes before it. Those of the first one were believed: one bit changed there, and nothing else was copied, that night and
/// once the disk was good again.
#[test]
fn breaking_a_damage_in_the_first_four_bytes_costs_the_first_block_alone() {
    let first = blocks(1).len();
    for bit in [0, 9, 18, 31] {
        let mut plain = blocks(4);
        plain[bit / 8] ^= 1 << (bit % 8);
        let folder = node(&format!("readable-first-{bit}"), &plain, 1_000);
        let expected = format!(
            "{}: damaged: {first} bytes from byte 0 hold no block. In the copy: 3 others",
            masked(&folder).display(),
        );
        assert_eq!(refusal(copied(&folder)), expected, "bit {bit}");
        write_as_a_node(&folder, &blocks(4), 1_000);
        assert_eq!(copied(&folder).unwrap().unwrap().blocks, 4, "bit {bit}");
    }
    // Of two blocks, nobody knows which one is right.
    let mut plain = two_blocks();
    plain[0] ^= 1;
    let folder = node("readable-first-of-two", &plain, 1_000);
    let told = refusal(copied(&folder));
    assert!(told.ends_with("damaged: its first blocks do not name the same network"), "{told}");
    assert!(!folder.join("copy").exists());
}

/// The transactions are named by 32 bytes of the header, and nothing looked at the 48 others: a false date went in the copy, and the good block was refused
/// for ever after. The work of this network of tests is so small that one changed header in two has it by chance.
#[test]
fn breaking_a_damaged_header_is_left_out_when_it_lost_its_work() {
    let first = blocks(1).len();
    let mut left_out = 0;
    for byte in (0..36).chain(68..80).step_by(4) {
        let mut plain = blocks(4);
        plain[first + 8 + byte] ^= 1;
        let folder = node(&format!("readable-header-{byte}"), &plain, 1_000);
        if copied(&folder).is_ok() {
            continue;
        }
        left_out += 1;
        write_as_a_node(&folder, &blocks(4), 1_000);
        assert_eq!(copied(&folder).unwrap().unwrap().blocks, 4, "byte {byte}");
    }
    assert!((3..=9).contains(&left_out), "{left_out} of 12");
}

/// A disk that lost some of a file gives zeros, as the room at its end.
#[test]
fn breaking_zeros_in_the_middle_are_not_the_end() {
    let folder = node("readable-zeros", &blocks(6), 1_000);
    let mut on_disk = fs::read(masked(&folder)).unwrap();
    on_disk[blocks(1).len() + 50..blocks(3).len() + 50].fill(0);
    fs::write(masked(&folder), on_disk).unwrap();
    let error = refusal(copied(&folder));
    assert!(error.ends_with("hold no block. In the copy: 3 others"), "{error}");
    let others = [blocks(1), blocks(6).split_off(blocks(4).len())].concat();
    assert!(fs::read(folder.join("copy")).unwrap() == others);
}

/// The folder has the files of another node already. All of them start with the same block, and it was written over.
#[test]
fn breaking_the_files_of_another_node_are_not_written_over() {
    let folder = node("readable-other", &two_blocks(), 1_000);
    let of_another = [blocks(1), blocks(3).split_off(blocks(2).len())].concat();
    let masked_still = fs::read(masked(&folder)).unwrap();
    let written_at = fs::metadata(masked(&folder)).unwrap().modified().unwrap();
    let before = written_at - Duration::from_secs(60);
    // `cp -p` of the file of the node gives its time, and is no copy to read.
    let there = [(of_another, before), (masked_still, written_at), (b"my notes".to_vec(), before)];
    for (there, time) in there {
        let copy = folder.write("copy", &there);
        File::options().write(true).open(&copy).unwrap().set_modified(time).unwrap();
        let expected = format!(
            "{}: this file has something else than the blocks of this node, and stays: give another folder",
            copy.display()
        );
        assert_eq!(refusal(copied(&folder)), expected);
        assert!(fs::read(copy).unwrap() == there);
    }
    assert_eq!(folder.names(), ["blocks", "copy"]);
}

/// The disk of the node loses a block that the copy of yesterday has.
#[test]
fn neutral_a_block_that_is_damaged_later_stays_in_the_copy() {
    let folder = node("readable-later", &blocks(4), 1_000);
    copied(&folder).unwrap();
    let mut plain = blocks(4);
    plain[blocks(1).len() + 5] ^= 1;
    write_as_a_node(&folder, &plain, 1_000);
    let later = SystemTime::now() + Duration::from_secs(10);
    File::options().write(true).open(masked(&folder)).unwrap().set_modified(later).unwrap();
    for _night in 0..2 {
        let told = refusal(copied(&folder));
        assert!(told.ends_with("hold no block. The copy has more, and stays as it is"), "{told}");
        assert!(fs::read(folder.join("copy")).unwrap() == blocks(4));
    }
}

/// The copy was made one night without a damaged block, and the node has it whole again.
#[test]
fn inverse_a_block_that_comes_back_takes_its_place_in_the_copy() {
    let mut plain = blocks(4);
    plain[blocks(1).len() + 5] ^= 1;
    let folder = node("readable-back", &plain, 1_000);
    copied(&folder).unwrap_err();
    write_as_a_node(&folder, &blocks(4), 1_000);
    assert_eq!(copied(&folder).unwrap().unwrap().blocks, 4);
    assert!(fs::read(folder.join("copy")).unwrap() == blocks(4));
}

/// Half of the last block is on the disk when we look, and the rest a moment later.
#[test]
fn neutral_a_node_that_is_writing_is_waited_for() {
    let folder = node("readable-writing", &two_blocks()[..blocks(1).len() + 100], 1_000);
    let (says, is_there) = channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            says.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            write_as_a_node(&folder, &two_blocks(), 1_000);
        });
        is_there.recv().unwrap();
        assert_eq!(copied(&folder).unwrap().unwrap().blocks, 2);
    });
    assert!(fs::read(folder.join("copy")).unwrap() == two_blocks());
}

#[test]
fn neutral_the_file_of_the_node_does_not_change() {
    let folder = node("readable-neutral", &two_blocks(), 100);
    let before = fs::read(masked(&folder)).unwrap();
    copied(&folder).unwrap();
    assert_eq!(fs::read(masked(&folder)).unwrap(), before);
}

/// The node goes on writing, and a night later the copy is made again: that file alone.
#[test]
fn neutral_a_second_copy_takes_what_is_new_alone() {
    let folder = node("readable-again", &blocks(1), 1_000);
    copied(&folder).unwrap();
    assert_eq!(copied(&folder).unwrap(), None);
    write_as_a_node(&folder, &two_blocks(), 1_000);
    let later = SystemTime::now() + Duration::from_secs(10);
    File::options().write(true).open(masked(&folder)).unwrap().set_modified(later).unwrap();
    assert_eq!(copied(&folder).unwrap().unwrap().blocks, 2);
    assert_eq!(fs::read(folder.join("copy")).unwrap(), two_blocks());
}

/// Linux dates a file to four milliseconds. When a block came in those of the one before, and just after we had read the file, no night took it.
#[test]
fn neutral_a_block_that_comes_just_after_another_is_not_forgotten() {
    for round in 0..40 {
        let folder = node(&format!("readable-just-after-{round}"), &blocks(1), 100_000);
        std::thread::scope(|scope| {
            let first_night = scope.spawn(|| copied(&folder).unwrap());
            std::thread::sleep(Duration::from_micros(100 * round));
            write_the_second_block(&folder);
            first_night.join().unwrap();
        });
        copied(&folder).unwrap();
        assert!(fs::read(folder.join("copy")).unwrap() == two_blocks(), "round {round}");
    }
}

#[test]
fn inverse_masking_the_copy_gives_the_file_of_the_node() {
    let folder = node("readable-inverse", &two_blocks(), 0);
    copied(&folder).unwrap();
    let copy = fs::read(folder.join("copy")).unwrap();
    assert_eq!(key().applied_to_file(copy), fs::read(masked(&folder)).unwrap());
}

/// With the date of its making, it passed for a good one when the node wrote the block again at that moment.
#[test]
fn derived_a_copy_that_lacks_a_block_is_older_than_the_file() {
    let mut plain = blocks(4);
    plain[blocks(1).len() + 5] ^= 1;
    let folder = node("readable-older", &plain, 1_000);
    copied(&folder).unwrap_err();
    assert!(date_of(&folder.join("copy")) < date_of(&masked(&folder)));
}

#[test]
fn derived_the_room_kept_for_the_next_blocks_is_not_copied() {
    let folder = node("readable-derived", &two_blocks(), 1_000);
    copied(&folder).unwrap();
    assert_eq!(fs::read(folder.join("copy")).unwrap(), two_blocks());
}
