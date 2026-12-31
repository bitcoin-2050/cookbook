use std::fs;

use bitcoin2050_primitives::Block;
use bitcoin2050_utxo_store::ApplyError;
use bitcoin2050_validation::ExecutionError;
use bitcoin2050_validation::chain::{BatchLimits, ChainError, FeedError};
use ledger::{Step, fault_in_words};
use sample_node::{
    Refused, SampleNode, blocks, empty_block_after, lost_block, record_places, too_rich,
};

use super::*;

#[path = "../shared/sample_node.rs"]
mod sample_node;

/// Ten blocks at once: a night of the sample is several batches.
const SMALL_BATCH: BatchLimits = BatchLimits { target_bytes: 1 << 20, max_blocks: 10 };
const HEADER_BYTES: usize = 80;

fn ledger(node: &SampleNode) -> Ledger {
    let network = network_called("regtest").unwrap();
    let mut ledger = Ledger::open(&node.blocks(), network, &node.own()).unwrap();
    ledger.batch = SMALL_BATCH;
    ledger
}

fn night(node: &SampleNode, blocks_left: usize) -> Result<Step, String> {
    ledger(node).catch_up(blocks_left, &mut |_| Ok(())).map_err(|error| error.to_string())
}

/// The height and the number of new blocks of a good night.
fn good_night(node: &SampleNode) -> (usize, usize) {
    let step = night(node, BLOCKS_LEFT_FOR_TOMORROW).unwrap();
    assert_eq!(trouble_of(&step), None);
    (step.height, step.new_blocks)
}

#[test]
fn passing_each_night_takes_the_new_blocks_only() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=60]);
    assert_eq!(good_night(&node), (54, 54));
    node.receive(&blocks());
    assert_eq!(good_night(&node), (116, 62));
    assert_eq!(good_night(&node), (116, 0));
}

/// Four blocks that were valid last night are replaced: they are taken back, with the coins that they made, and the coins are those of
/// a ledger that never saw them.
#[test]
fn passing_a_branch_that_lost_is_taken_back() {
    let node = SampleNode::new();
    let mut lost = blocks()[..=100].to_vec();
    for height in 101..=104 {
        lost.push(empty_block_after(lost.last().unwrap(), height, 7));
    }
    node.receive(&lost);
    assert_eq!(night(&node, 0).unwrap().height, 104);

    // The node now has both branches in its files, and the records of the blocks to take back.
    node.receive(&[lost.clone(), blocks()[101..].to_vec()].concat());
    node.receive_records_without_coins(&lost[1..]);
    let step = night(&node, 0).unwrap();
    assert_eq!((step.height, step.new_blocks, step.taken_back), (122, 22, 4));
    assert_eq!(step.coin_count, 126);
}

/// The coins that come back are those that the blocks had spent: after them, the ledger is that of a node that stopped there.
#[test]
fn inverse_blocks_with_payments_go_back_and_come_again() {
    let node = SampleNode::of_the_sample();
    assert_eq!(night(&node, 0).unwrap().coin_count, 126);
    let name_of = |height: usize| Block::decode_exact(&blocks()[height]).unwrap().block_hash();
    for height in [118, 112, 105] {
        let stopped_there = SampleNode::new();
        stopped_there.receive(&blocks()[..=height]);
        let expected = night(&stopped_there, 0).unwrap().coin_count;

        let ledger = ledger(&node);
        let back = ledger.stand_after(&name_of(height)).unwrap().unwrap();
        assert_eq!((back.height, back.taken_back), (height, 122 - height));
        assert_eq!(back.coin_count, expected, "block {height}");
        let again = ledger.stand_after(&name_of(122)).unwrap().unwrap();
        assert_eq!((again.new_blocks, again.coin_count), (122 - height, 126));
    }
}

/// The change is found the night that it comes, and what was valid before stays.
#[test]
fn breaking_a_bad_block_stops_the_night_and_keeps_what_is_before() {
    let node = SampleNode::new();
    let mut changed = blocks();
    *changed[113].last_mut().unwrap() ^= 1;
    node.receive(&changed);
    let step = night(&node, 6).unwrap();
    let trouble = trouble_of(&step).unwrap();
    assert!(trouble.starts_with("block 113 is BAD: bad-txnmrklroot: "), "{trouble}");
    // Blocks 111 and 112 are in the same batch as the bad one, and are kept.
    assert_eq!(step.height, 112);
    node.receive(&blocks());
    assert_eq!(good_night(&node), (116, 4));
}

/// Everything after the block 59 is replaced by random bytes: this is not the end of a shorter chain.
#[test]
fn breaking_a_file_whose_end_is_damaged_is_not_a_good_night() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=59]);
    let file = node.blocks().join("blk00000.dat");
    let mut bytes = fs::read(&file).unwrap();
    bytes.extend((0..30_000_u32).map(|place| (place * place % 251) as u8 | 1));
    fs::write(&file, bytes).unwrap();
    let error = night(&node, 6).unwrap_err();
    assert!(error.starts_with("damaged file: blk00000.dat at byte "), "{error}");
}

/// The block 117 takes one satoshi too many. The node refused it, and keeps it in its files: its disk is good.
#[test]
fn neutral_a_block_that_the_node_refused_is_no_damage() {
    let node = SampleNode::new();
    let mut with_a_refused_one = blocks()[..=116].to_vec();
    with_a_refused_one.push(too_rich(&blocks()[117]));
    node.receive(&with_a_refused_one);
    let mut ledger = ledger(&node);
    let step = ledger.catch_up(0, &mut |_| Ok(())).unwrap();
    assert_eq!((step.height, step.new_blocks), (116, 116));
    let refusal = step.refusal.unwrap();
    assert!(refusal.may_be_refused_by_the_node && refusal.why.starts_with("bad-cb-amount: "));
    // Then the good one comes, and the chain goes on.
    with_a_refused_one.push(blocks()[117].clone());
    node.receive(&with_a_refused_one);
    let step = ledger.catch_up(0, &mut |_| Ok(())).unwrap();
    assert_eq!((step.height, step.refusal), (117, None));

    // Two bad blocks at the same height, and nothing good: it goes no further, and does not go round in circles.
    let node = SampleNode::new();
    let bad = too_rich(&blocks()[117]);
    node.receive(&[blocks()[..=116].to_vec(), vec![bad.clone(), too_rich(&bad)]].concat());
    let step = night(&node, 0).unwrap();
    assert_eq!((step.height, step.new_blocks), (116, 116));
    assert!(step.refusal.is_some());

    // A node that goes on after it has accepted it: this one is not good.
    let mut followed = blocks()[..=116].to_vec();
    followed.push(too_rich(&blocks()[117]));
    followed.push(empty_block_after(&followed[117], 118, 1));
    let node = SampleNode::new();
    node.receive(&followed);
    let refusal = night(&node, 0).unwrap().refusal.unwrap();
    assert_eq!((refusal.height, refusal.may_be_refused_by_the_node), (117, false));
}

/// The branch of a refused block is visited, then left: what is counted is the way from the last night to this one.
#[test]
fn derived_blocks_gone_through_twice_are_counted_once() {
    let (node, refused) = (SampleNode::new(), Refused::branch_of_two());
    node.receive(&refused.taken);
    node.receive_records_without_coins(&refused.taken[1..]);
    assert_eq!(night(&node, 0).unwrap().new_blocks, 101);

    let next = empty_block_after(&refused.taken[101], 102, 1);
    node.receive(&[refused.blocks(), vec![next]].concat());
    let step = night(&node, 0).unwrap();
    assert_eq!((step.height, step.new_blocks, step.taken_back), (102, 1, 0));
    assert_eq!(step.refusal.unwrap().height, 101);
}

/// The disk is full in the middle of a night. The sentence says it, and what to do, and speaks of no fault of the program.
#[test]
fn breaking_a_full_disk_is_said_in_plain_words() {
    let description = "appending to journal 3: No space left on device".to_owned();
    let error = ApplyError::Storage { description };
    let fault = ChainError::Execution(ExecutionError::Store { position: 124, error });
    assert_eq!(
        fault_in_words(&FeedError::Validation(fault)),
        "appending to journal 3: No space left on device. \
         The coins are safe: once that is put right, it goes on"
    );
}

#[test]
fn breaking_the_files_of_another_node_are_told() {
    let node = SampleNode::new();
    node.receive(&blocks());
    assert_eq!(good_night(&node), (116, 116));
    node.receive(&blocks()[..=100]);
    let step = night(&node, 6).unwrap();
    assert_eq!((step.height, step.lost), (100, Some(101)));
    let words = "block 101 is missing or damaged, and it was valid last time";
    assert_eq!(trouble_of(&step).as_deref(), Some(words));
    // The blocks are there again: the ledger did not move.
    node.receive(&blocks());
    assert_eq!(good_night(&node), (116, 0));
}

#[test]
fn breaking_a_folder_that_is_damaged_or_taken_says_what_to_do() {
    let node = SampleNode::new();
    node.receive(&blocks());
    let ledger_at_work = ledger(&node);
    ledger_at_work.stand_after(&network_called("regtest").unwrap().1.genesis_block_hash()).unwrap();
    let held = ledger_at_work.coins_and_headers().unwrap();
    let error = night(&node, 6).unwrap_err();
    assert!(error.ends_with("coins: another program is at work there"), "{error}");
    drop(held);

    good_night(&node);
    for entry in fs::read_dir(node.own().join("coins")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            fs::write(path, b"no longer a store").unwrap();
        }
    }
    let error = night(&node, 6).unwrap_err();
    let advice =
        format!("Remove the folder {}, and start again from the first block", node.own().display());
    assert!(error.ends_with(&advice), "{error}");
}

/// One bit beside the block that lost, or the end of the files cut between two blocks: both looked like a node with fewer blocks.
#[test]
fn breaking_the_end_of_the_chain_never_goes_without_a_word() {
    for place in record_places() {
        let node = SampleNode::of_the_sample();
        node.change_bit(place, 0);
        let error = night(&node, 6).unwrap_err();
        let expected = format!("damaged file: blk00000.dat at byte {place}: ");
        assert!(error.starts_with(&expected), "{error}");
    }
    // Right after each of the two blocks of one height: the coins follow the one that won.
    for file_end in record_places().into_iter().skip(1) {
        let node = SampleNode::of_the_sample();
        node.cut_at(file_end);
        assert!(trouble_of(&night(&node, 6).unwrap()).is_some(), "{file_end}");
    }
    let node = SampleNode::of_the_sample();
    node.cut_after(24);
    let step = night(&node, 6).unwrap();
    assert_eq!((step.height, step.cut_after), (18, Some(24)));
    let trouble = trouble_of(&step).unwrap();
    assert!(trouble.starts_with("the files end at block 24, and the node had taken one more: "));
}

/// What a full disk or another account refuses takes no coin away: nobody has to start again from the first block for that.
#[test]
fn neutral_a_folder_that_cannot_be_opened_today_is_not_thrown_away() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=60]);
    good_night(&node);
    let (lock, aside) = (node.own().join("coins").join("LOCK"), node.inside("lock-of-before"));
    fs::rename(&lock, &aside).unwrap();
    fs::create_dir(&lock).unwrap();
    let error = night(&node, 6).unwrap_err();
    assert!(error.contains("LOCK: "), "{error}");
    assert!(error.ends_with(". The coins are safe: once that is put right, it goes on"), "{error}");

    fs::remove_dir(&lock).unwrap();
    fs::rename(&aside, &lock).unwrap();
    node.receive(&blocks());
    assert_eq!(good_night(&node), (116, 62));
}

/// One night: the new blocks, then the part of the old ones.
fn part_of_tonight(node: &SampleNode) -> Part {
    let mut ledger = ledger(node);
    let step = ledger.catch_up(BLOCKS_LEFT_FOR_TOMORROW, &mut |_| Ok(())).unwrap();
    read_a_part_again(&ledger, &node.own(), step.height + 1 - step.new_blocks).unwrap()
}

#[test]
fn passing_the_whole_chain_is_read_again_in_a_month() {
    let node = SampleNode::new();
    node.receive(&blocks());
    good_night(&node);
    let mut next = 0;
    for _ in 0..30 {
        let part = part_of_tonight(&node);
        assert_eq!((part.blocks.start, part.damage), (next, None));
        next = part.blocks.end;
    }
    assert_eq!(next, 117);
    assert_eq!(part_of_tonight(&node).blocks, 0..4);
}

/// The disk loses one bit of a block that was valid. It is found in the month, then said each night until it is right again.
#[test]
fn breaking_a_bit_lost_in_an_old_block_is_found() {
    let node = SampleNode::new();
    node.receive(&blocks());
    good_night(&node);
    let mut damaged = blocks();
    *damaged[50].last_mut().unwrap() ^= 1;
    node.receive(&damaged);
    let found = (0..30).map(|_| part_of_tonight(&node)).find(|part| part.damage.is_some());
    let found = found.unwrap();
    assert_eq!(found.blocks, 48..52);
    let words = "block 50 is damaged: it is not what its header says, blk00000.dat at byte ";
    assert!(found.damage.as_ref().unwrap().starts_with(words), "{:?}", found.damage);
    assert_eq!(part_of_tonight(&node), found);
    node.receive(&blocks());
    assert_eq!(part_of_tonight(&node), Part { blocks: 48..52, damage: None });
    assert_eq!(part_of_tonight(&node).blocks, 52..56);
}

/// The first night has read them all already. A file that is gone, damaged, or of a longer chain starts the month again.
#[test]
fn neutral_the_month_starts_again_when_nothing_says_where_it_was() {
    let node = SampleNode::new();
    node.receive(&blocks());
    assert_eq!(part_of_tonight(&node).blocks, 0..1);
    for text in ["", "no number", "500", "-3"] {
        fs::write(node.own().join("read-again"), text).unwrap();
        assert_eq!(part_of_tonight(&node).blocks, 0..4, "{text}");
    }
    fs::remove_file(node.own().join("read-again")).unwrap();
    assert_eq!(part_of_tonight(&node).blocks, 0..4);
}

/// Somebody who may write in the folder put links under the names that the program uses. It writes files of its own there, and nothing through them.
#[test]
#[cfg(unix)]
fn breaking_a_link_in_its_folder_leads_to_no_other_file() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=60]);
    good_night(&node);
    let precious = node.inside("precious");
    fs::write(&precious, "the only copy").unwrap();
    for name in ["headers", "headers.unfinished", "read-again", "read-again.unfinished"] {
        let _ = fs::remove_file(node.own().join(name)); // some are not there
        std::os::unix::fs::symlink(&precious, node.own().join(name)).unwrap();
    }
    node.receive(&blocks());
    assert_eq!(part_of_tonight(&node).blocks, 0..2);
    assert_eq!(fs::read_to_string(&precious).unwrap(), "the only copy");
    assert_eq!(part_of_tonight(&node).blocks, 2..6);
    let own_files = ["headers", "read-again"].map(|name| node.own().join(name));
    assert!(own_files.iter().all(|file| fs::symlink_metadata(file).unwrap().is_file()));
}

/// The headers are kept to save time: without them, or with others, the night only takes longer.
#[test]
fn neutral_the_file_of_the_headers_can_be_lost_or_damaged() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=60]);
    good_night(&node);
    let kept = node.own().join("headers");
    fs::remove_file(&kept).unwrap();
    node.receive(&blocks()[..=80]);
    assert_eq!(good_night(&node), (74, 20));

    let mut damaged = fs::read(&kept).unwrap();
    damaged[30 * HEADER_BYTES] ^= 1;
    damaged.truncate(40 * HEADER_BYTES + 7);
    fs::write(&kept, damaged).unwrap();
    node.receive(&blocks());
    assert_eq!(good_night(&node), (116, 42));
    let expected: Vec<u8> =
        blocks()[..=116].iter().flat_map(|block| block[..HEADER_BYTES].to_vec()).collect();
    assert!(fs::read(&kept).unwrap() == expected);
}

/// Stopped after two batches, as by a power cut: the next night goes on from there, and finds the same coins.
#[test]
fn inverse_a_night_cut_short_gives_the_coins_of_a_whole_one() {
    let (whole, cut) = (SampleNode::new(), SampleNode::new());
    whole.receive(&blocks());
    let expected = night(&whole, 6).unwrap().coin_count;

    cut.receive(&blocks());
    let stopped = ledger(&cut).catch_up(6, &mut |height| {
        if height < 20 { Ok(()) } else { Err(io::Error::other("no more power")) }
    });
    assert_eq!(stopped.unwrap_err().to_string(), "store: no more power");
    let step = night(&cut, 6).unwrap();
    assert_eq!((step.height, step.new_blocks, step.coin_count), (116, 96, expected));
}

#[test]
fn derived_a_missing_block_is_told_and_the_blocks_after_it_counted() {
    let node = SampleNode::new();
    let mut missing = blocks();
    missing.remove(90);
    node.receive(&missing);
    let step = night(&node, 6).unwrap();
    assert_eq!((step.height, step.unlinked_blocks), (83, 32));
    let words = "a block is missing or damaged after that: 32 others wait for it";
    assert_eq!(trouble_of(&step).as_deref(), Some(words));
}

/// A block that lost is damaged on the disk. The chain went on long ago, and nobody will ever read it: no mail every night for that.
#[test]
fn neutral_a_damaged_block_that_lost_wakes_nobody_up() {
    let node = SampleNode::new();
    let mut lost = lost_block();
    lost[10] ^= 1;
    let mut kept = blocks();
    kept.insert(116, lost);
    node.receive(&kept);
    assert_eq!(good_night(&node), (116, 116));
}

/// The block of the sample that lost: the node wrote both, and followed the other one.
#[test]
fn derived_a_block_that_lost_can_be_visited() {
    let node = SampleNode::of_the_sample();
    night(&node, 0).unwrap();
    let lost = Block::decode_exact(&lost_block()).unwrap().block_hash();
    let step = ledger(&node).stand_after(&lost).unwrap().unwrap();
    assert_eq!((step.height, step.new_blocks, step.taken_back), (115, 1, 8));
}

/// `catch_up` gives no error for a block that is missing or lost: whoever copied the page had a good night, eight times out of eight.
#[test]
fn derived_the_code_of_the_page_asks_for_the_trouble() {
    let page = include_str!("../README.md").replace("\r\n", "\n");
    let asked =
        "if let Some(trouble) = trouble_of(&step) {\n    return Err(trouble.into());\n}\n```";
    assert_eq!(page.matches(asked).count(), 1);
}
