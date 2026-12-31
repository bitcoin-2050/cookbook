use std::fs;

use bitcoin2050_block_files::{NetworkMagic, NodeChain};
use sample_node::{SampleNode, blocks, lost_block, record_places, sample_folder, too_rich};

use super::*;
use ledger::Ledger;

#[path = "../shared/sample_node.rs"]
mod sample_node;

/// The verdict on a backup, against the node of the sample.
fn verdict_on(backup: &SampleNode) -> Result<String, String> {
    let network = network_called("regtest").unwrap();
    let found = compare(&sample_folder(), &backup.blocks(), network, &backup.own());
    found.map_err(|error| error.to_string())?.verdict()
}

fn backup_of(blocks: &[Vec<u8>]) -> SampleNode {
    let backup = SampleNode::new();
    backup.receive(blocks);
    backup
}

#[test]
fn passing_a_backup_of_last_week_is_good() {
    assert_eq!(verdict_on(&backup_of(&blocks())), Ok("0 blocks behind the node".to_owned()));
    let last_week = backup_of(&blocks()[..=100]);
    assert_eq!(verdict_on(&last_week), Ok("22 blocks behind the node".to_owned()));
    let of_yesterday = backup_of(&blocks()[..=121]);
    assert_eq!(verdict_on(&of_yesterday), Ok("1 block behind the node".to_owned()));
    // The next week, the same backup has the new blocks too.
    last_week.receive(&blocks());
    assert_eq!(verdict_on(&last_week), Ok("0 blocks behind the node".to_owned()));
}

#[test]
fn breaking_a_backup_with_a_missing_or_a_damaged_block_is_bad() {
    let mut missing = blocks();
    missing.remove(80);
    let words = "block 80 is missing, 42 others wait after it";
    assert_eq!(verdict_on(&backup_of(&missing)), Err(words.to_owned()));
    let mut missing = blocks()[..=81].to_vec();
    missing.remove(80);
    let words = "block 80 is missing, another one waits after it";
    assert_eq!(verdict_on(&backup_of(&missing)), Err(words.to_owned()));

    let mut damaged = blocks();
    *damaged[113].last_mut().unwrap() ^= 1;
    let error = verdict_on(&backup_of(&damaged)).unwrap_err();
    assert!(error.starts_with("block 113: bad-txnmrklroot: "), "{error}");
}

/// Nothing comes after it to say that it is damaged. One bit of the name of the block before, of the root of its transactions, of its difficulty.
#[test]
fn breaking_a_damaged_header_of_the_last_block_is_bad() {
    let expected =
        [(4, "damaged file: "), (36, "block 122: high-hash: "), (72, "block 122: bad-diffbits: ")];
    for (place, words) in expected {
        let mut damaged = blocks();
        damaged[122][place] ^= 1;
        let error = verdict_on(&backup_of(&damaged)).unwrap_err();
        assert!(error.contains(words), "byte {place}: {error}");
    }
}

/// It was good last week. Since then, the disk has lost one bit of an old block, that no new block makes it read again.
#[test]
fn breaking_a_block_damaged_since_last_time_is_found() {
    let backup = SampleNode::of_the_sample();
    assert_eq!(verdict_on(&backup), Ok("0 blocks behind the node".to_owned()));
    let chain = NodeChain::open(&sample_folder(), NetworkMagic::REGTEST).unwrap();
    for height in [1, 60, 122] {
        let start = chain.block_at(height).unwrap().location.block_offset_bytes();
        let mut bytes = fs::read(sample_folder().join("blk00000.dat")).unwrap();
        bytes[usize::try_from(start).unwrap() + 150] ^= 1;
        fs::write(backup.blocks().join("blk00000.dat"), bytes).unwrap();
        let words = format!(
            "block {height} is damaged: it is not what its header says, blk00000.dat at byte {}",
            start - 8
        );
        assert_eq!(verdict_on(&backup), Err(words));
    }
}

/// The header of an old block is damaged, and it was good last week: the block is named, and not the last one of that time.
#[test]
fn breaking_a_header_damaged_since_last_time_names_its_block() {
    let backup = SampleNode::of_the_sample();
    assert_eq!(verdict_on(&backup), Ok("0 blocks behind the node".to_owned()));
    let whole = fs::read(sample_folder().join("blk00000.dat")).unwrap();
    let damaged = with_a_damaged_header(&whole, 19);
    fs::write(backup.blocks().join("blk00000.dat"), damaged).unwrap();
    let words = "block 19 is missing or damaged, and it was valid last time";
    let place = "damaged file: blk00000.dat at byte 5117: the header of this block has changed since it was mined";
    assert_eq!(verdict_on(&backup), Err(format!("{words}: {place}")));
    // The cable is changed, and the copy made again.
    fs::write(backup.blocks().join("blk00000.dat"), whole).unwrap();
    assert_eq!(verdict_on(&backup), Ok("0 blocks behind the node".to_owned()));
}

/// The bytes of the file of the sample, with one bit changed in the name that a block gives to the one before it.
fn with_a_damaged_header(file: &[u8], height: u32) -> Vec<u8> {
    with_a_change_at(file, height, 10)
}

fn with_a_change_at(file: &[u8], height: u32, byte_of_the_header: usize) -> Vec<u8> {
    let chain = NodeChain::open(&sample_folder(), NetworkMagic::REGTEST).unwrap();
    let start = chain.block_at(height).unwrap().location.block_offset_bytes();
    let mut bytes = file.to_vec();
    bytes[usize::try_from(start).unwrap() + byte_of_the_header] ^= 1;
    bytes
}

/// Thirty-two bytes of the header name the transactions. Changed there, the block has another name, nothing says that it is this one, and its place in the
/// file was not told.
#[test]
fn breaking_a_change_anywhere_in_a_header_is_told_with_its_place() {
    let backup = SampleNode::of_the_sample();
    verdict_on(&backup).unwrap();
    let whole = fs::read(sample_folder().join("blk00000.dat")).unwrap();
    for byte in (0..80).step_by(8) {
        fs::write(backup.blocks().join("blk00000.dat"), with_a_change_at(&whole, 19, byte))
            .unwrap();
        let told = verdict_on(&backup).unwrap_err();
        let words = "block 19 is missing or damaged, and it was valid last time: ";
        assert!(
            told.starts_with(words) && told.contains("blk00000.dat at byte 5117"),
            "{byte}: {told}"
        );
    }
}

/// A block that lost is of no use to anybody. Damaged, it follows nothing any more, and no block is missing for all that.
#[test]
fn neutral_a_damaged_block_that_lost_makes_no_bad_backup() {
    let mut lost = lost_block();
    lost[10] ^= 1;
    for place in [116, 123] {
        let mut kept = blocks();
        kept.insert(place, lost.clone());
        assert_eq!(verdict_on(&backup_of(&kept)), Ok("0 blocks behind the node".to_owned()));
    }
    // An old copy, whose next blocks are not there: it is behind, and nothing else.
    let mut old = blocks()[..=100].to_vec();
    old.push(lost.clone());
    assert_eq!(verdict_on(&backup_of(&old)), Ok("22 blocks behind the node".to_owned()));
    // A block that is really missing is still said, with the damaged one beside.
    let mut missing = blocks();
    missing.remove(80);
    missing.push(lost);
    let words = "block 80 is missing, 43 others wait after it";
    assert_eq!(verdict_on(&backup_of(&missing)), Err(words.to_owned()));
}

/// Everything after the block 59 is lost under random bytes: half of the backup is gone.
#[test]
fn breaking_a_backup_whose_end_is_damaged_is_not_an_old_one() {
    let backup = backup_of(&blocks()[..=59]);
    let file = backup.blocks().join("blk00000.dat");
    let mut bytes = fs::read(&file).unwrap();
    bytes.extend((0..30_000_u32).map(|place| (place * place % 251) as u8 | 1));
    fs::write(&file, bytes).unwrap();
    let error = verdict_on(&backup).unwrap_err();
    let expected = format!("{}: damaged file: blk00000.dat at byte ", backup.blocks().display());
    assert!(error.starts_with(&expected), "{error}");
}

/// The sample up to the block 114, then `count` blocks that its node does not have.
fn other_branch(count: u32) -> SampleNode {
    let mut other = blocks()[..=114].to_vec();
    for height in 115..115 + count {
        other.push(sample_node::empty_block_after(&other[other.len() - 1], height, 9));
    }
    backup_of(&other)
}

/// The backup was made on Sunday, and the network replaced its last block a minute later, as it does now and then. A node that starts from it
/// goes back by itself, and it was called bad.
#[test]
fn neutral_the_last_blocks_that_were_replaced_since_make_no_bad_backup() {
    let mut on_sunday = blocks()[..=114].to_vec();
    on_sunday.push(lost_block());
    let words = "8 blocks behind the node, that replaced the last block of the backup since";
    assert_eq!(verdict_on(&backup_of(&on_sunday)), Ok(words.to_owned()));
    let words = "8 blocks behind the node, that replaced the last 6 blocks of the backup since";
    assert_eq!(verdict_on(&other_branch(6)), Ok(words.to_owned()));
}

/// The backup of a node that followed another branch for long: valid, and of no use for this one.
#[test]
fn breaking_the_backup_of_another_chain_is_bad() {
    let words = "after block 114, it is not the chain of the node: its last 7 blocks are others";
    assert_eq!(verdict_on(&other_branch(7)), Err(words.to_owned()));
}

/// A node writes the blocks as they arrive, not in the order of the chain.
#[test]
fn neutral_the_order_of_the_blocks_in_the_files_changes_nothing() {
    let mut shuffled = blocks();
    shuffled[1..].reverse();
    assert_eq!(verdict_on(&backup_of(&shuffled)), Ok("0 blocks behind the node".to_owned()));
}

/// The node refused a block, and it is in its files, so it is in the copy too.
#[test]
fn neutral_a_block_that_the_node_refused_makes_no_bad_backup() {
    let mut kept = blocks();
    kept.push(too_rich(&sample_node::empty_block_after(&blocks()[122], 123, 1)));
    let (node, backup) = (backup_of(&kept), backup_of(&kept));
    let network = network_called("regtest").unwrap();
    let found = compare(&node.blocks(), &backup.blocks(), network, &backup.own()).unwrap();
    assert_eq!((found.backup_height, found.node_height), (122, 122));
    assert_eq!(found.verdict(), Ok("0 blocks behind the node".to_owned()));
    // And its copy, against a node that never received it.
    assert_eq!(verdict_on(&backup), Ok("0 blocks behind the node".to_owned()));
}

/// A bad block, then a good one in its place. The backup is read twice: the second time, all of it was valid already.
#[test]
fn neutral_a_good_block_in_the_place_of_a_refused_one_is_the_last_of_both() {
    let bad = too_rich(&sample_node::empty_block_after(&blocks()[122], 123, 1));
    let good = sample_node::empty_block_after(&blocks()[122], 123, 2);
    let kept = [blocks(), vec![bad, good]].concat();
    let (node, backup) = (backup_of(&kept), backup_of(&kept));
    // The node keeps the coins that its last block spent, to go back when another branch wins.
    backup.receive_records_without_coins(&kept[124..]);
    let network = network_called("regtest").unwrap();
    for _ in 0..2 {
        let found = compare(&node.blocks(), &backup.blocks(), network, &backup.own()).unwrap();
        assert_eq!((found.backup_height, found.node_height), (123, 123));
        assert_eq!(found.verdict(), Ok("0 blocks behind the node".to_owned()));
    }
}

#[test]
fn inverse_a_node_that_is_behind_its_backup_is_told() {
    let (node, backup) = (backup_of(&blocks()[..=100]), backup_of(&blocks()));
    let network = network_called("regtest").unwrap();
    let found = compare(&node.blocks(), &backup.blocks(), network, &backup.own()).unwrap();
    assert_eq!(found.verdict(), Ok("22 blocks ahead of the node".to_owned()));
}

#[test]
fn derived_the_folder_at_fault_is_named() {
    let empty = SampleNode::new();
    let error = verdict_on(&empty).unwrap_err();
    assert_eq!(error, format!("{} has no blk*.dat file", empty.blocks().display()));
    let network = network_called("regtest").unwrap();
    let nowhere = empty.inside("nowhere");
    for (node, backup) in [(sample_folder(), nowhere.clone()), (nowhere.clone(), sample_folder())] {
        let error = compare(&node, &backup, network, &empty.own()).unwrap_err().to_string();
        assert_eq!(error, format!("there is no folder {}", nowhere.display()));
    }
}

/// One bit in front of a block. Beside the block that lost, the copy was called good, eight blocks behind the node.
#[test]
fn breaking_a_bit_in_front_of_any_block_makes_a_bad_backup() {
    for place in record_places() {
        let backup = SampleNode::of_the_sample();
        backup.change_bit(place, 0);
        let error = verdict_on(&backup).unwrap_err();
        let file = backup.blocks().display().to_string();
        let expected = format!("{file}: damaged file: blk00000.dat at byte {place}: ");
        assert!(error.starts_with(&expected), "{error}");
    }
}

/// It was good last week. One bit in front of a block, and nobody can read those that come after it in the file: the first of them is named, with the
/// place of the damage.
#[test]
fn breaking_a_file_damaged_since_last_time_names_the_block_and_the_byte() {
    let backup = SampleNode::of_the_sample();
    assert_eq!(verdict_on(&backup), Ok("0 blocks behind the node".to_owned()));
    let whole = fs::read(sample_folder().join("blk00000.dat")).unwrap();
    let chain = NodeChain::open(&sample_folder(), NetworkMagic::REGTEST).unwrap();
    for height in [0, 1, 60, 115, 116, 122] {
        let place = chain.block_at(height).unwrap().location.record_offset_bytes;
        fs::write(backup.blocks().join("blk00000.dat"), &whole).unwrap();
        backup.change_bit(place, 0);
        let error = verdict_on(&backup).unwrap_err();
        let expected = format!(
            "block {height} is missing or damaged, and it was valid last time: \
             damaged file: blk00000.dat at byte {place}: the record starts with "
        );
        assert!(error.starts_with(&expected), "{error}");
    }
    fs::write(backup.blocks().join("blk00000.dat"), whole).unwrap();
    assert_eq!(verdict_on(&backup), Ok("0 blocks behind the node".to_owned()));
}

/// The damage took a block that lost, and nothing of the chain of last time: there is only a place to tell.
#[test]
fn neutral_a_damage_that_takes_no_block_of_last_time_names_none() {
    let backup = SampleNode::of_the_sample();
    backup.cut_after(114);
    let network = network_called("regtest").unwrap();
    let mut ledger = Ledger::open(&backup.blocks(), network, &backup.own()).unwrap();
    assert_eq!(ledger.catch_up(0, &mut |_| Ok(())).unwrap().height, 114);
    let again = SampleNode::of_the_sample();
    fs::copy(again.blocks().join("blk00000.dat"), backup.blocks().join("blk00000.dat")).unwrap();
    let place = record_places()[115];
    backup.change_bit(place, 0);
    let error = ledger.catch_up(0, &mut |_| Ok(())).unwrap_err().to_string();
    assert!(error.starts_with(&format!("damaged file: blk00000.dat at byte {place}: ")), "{error}");
}

/// The copy of this night stopped just between two blocks, and its files `rev*.dat` are whole: it is no old copy.
#[test]
fn breaking_a_backup_whose_end_is_lost_between_two_blocks_is_bad() {
    let words = "its end is lost: its files rev*.dat are those of a node that had more blocks";
    for height in [0, 24, 114, 115] {
        let backup = SampleNode::of_the_sample();
        backup.cut_after(height);
        assert_eq!(verdict_on(&backup), Err(words.to_owned()), "block {height}");
    }
    // An old one has the coins of its own blocks alone.
    let old = backup_of(&blocks()[..=24]);
    let network = NetworkMagic::REGTEST;
    let whole = NodeChain::open(&sample_folder(), network).unwrap();
    old.receive_records_without_coins(&blocks()[1..=24]);
    assert!(whole.block_at(25).is_some());
    assert_eq!(verdict_on(&old), Ok("98 blocks behind the node".to_owned()));
}

/// The node was running: a few blocks came between the copy of its blocks and that of their coins. A node goes on from there.
#[test]
fn neutral_a_few_blocks_that_came_during_the_copy_make_no_bad_backup() {
    for (height, late) in [(116, "6 blocks"), (121, "1 block"), (122, "0 blocks")] {
        let backup = SampleNode::of_the_sample();
        backup.cut_after(height);
        assert_eq!(verdict_on(&backup), Ok(format!("{late} behind the node")));
    }
}
