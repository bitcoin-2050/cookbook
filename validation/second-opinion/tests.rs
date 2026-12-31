use sample_node::{
    Refused, SampleNode, blocks, empty_block_after, lost_block, mined_again, record_places,
    too_rich,
};

use std::time::{Duration, Instant};

use super::*;
use files::WatchedFiles;
use ledger::Ledger;
use node::Standing::{Ahead, Late, Lost, OutOfSight, Silent, Stuck, WithUs};
#[cfg(unix)]
use node::height_told_within;
use node::{LONGEST_SILENCE, Node, Standing, height_told_by};
use opinion::{Alarm, look, not_in_the_files, refused_by_the_node, silent_for_long};

#[path = "../shared/sample_node.rs"]
mod sample_node;

fn ledger(node: &SampleNode) -> Ledger {
    let network = network_called("regtest").unwrap();
    Ledger::open(&node.blocks(), network, &node.own()).unwrap()
}

#[test]
fn passing_each_block_of_the_node_is_judged_as_it_comes() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=121]);
    let mut ledger = ledger(&node);
    assert_eq!(look(&mut ledger).unwrap(), ["valid up to block 121, 121 new, 125 coins"]);
    node.receive(&blocks());
    assert_eq!(look(&mut ledger).unwrap(), ["valid up to block 122, 1 new, 126 coins"]);
    assert_eq!(look(&mut ledger).unwrap(), [""; 0]);
}

/// The disk loses one bit of a block that lost, in its header or behind it. The node and we agree on all the others: nobody closes anything for that.
#[test]
fn neutral_a_damaged_block_that_lost_is_no_disagreement() {
    for place in (0..80).step_by(7).chain([150]) {
        let node = SampleNode::new();
        let mut lost = lost_block();
        lost[place] ^= 1;
        let mut kept = blocks();
        kept.insert(116, lost);
        node.receive(&kept);
        let lines = look(&mut ledger(&node)).unwrap();
        assert_eq!(lines, ["valid up to block 122, 122 new, 126 coins"], "byte {place}");
    }
}

/// One bit in front of a block. Beside the block that lost, the end of the chain went away without a word. This one is said, and the node is not to blame.
#[test]
fn breaking_a_bit_in_front_of_any_block_is_said() {
    for place in record_places() {
        let node = SampleNode::of_the_sample();
        node.change_bit(place, 0);
        let alarm = look(&mut ledger(&node)).unwrap_err();
        let Alarm::Unreadable(error) = alarm else { panic!("{alarm:?}") };
        let expected = format!("damaged file: blk00000.dat at byte {place}: ");
        assert!(error.to_string().starts_with(&expected), "{error}");
    }
}

/// The end of the files is lost, just between two blocks. It is said, as is a block that waits for another one.
#[test]
fn breaking_files_that_end_before_the_node_are_told() {
    let node = SampleNode::of_the_sample();
    node.cut_after(24);
    let lines = look(&mut ledger(&node)).unwrap();
    assert_eq!(lines[0], "valid up to block 24, 24 new, 24 coins");
    let expected = "the files end at block 24, and the node had taken one more: ";
    assert!(lines[1].starts_with(expected), "{}", lines[1]);
}

/// The node takes a block that pays its miner one satoshi too many, and goes on after it.
#[test]
fn breaking_a_node_that_follows_a_bad_block_is_an_alarm() {
    let node = SampleNode::new();
    let mut followed = blocks()[..=121].to_vec();
    followed.push(too_rich(&blocks()[122]));
    node.receive(&followed);
    let mut ledger = ledger(&node);
    let lines = look(&mut ledger).unwrap();
    assert_eq!(lines[0], "valid up to block 121, 121 new, 125 coins");
    // As long as nothing follows it, the node may have refused it too.
    assert!(lines[1].starts_with("block 122 REFUSED: bad-cb-amount: "), "{}", lines[1]);
    assert!(lines[1].ends_with(". The node did not go on after it"), "{}", lines[1]);
    assert_eq!(look(&mut ledger).unwrap(), [""; 0]);

    followed.push(empty_block_after(&followed[122], 123, 1));
    node.receive(&followed);
    let alarm = look(&mut ledger).unwrap_err();
    let Alarm::Disagreement(words) = alarm else { panic!("{alarm:?}") };
    assert!(words.starts_with("block 122 REFUSED: bad-cb-amount: "), "{words}");
}

/// What another program calls. One look ends by itself, and the alarm ends the watch, with the words to send to whoever is on call.
#[test]
fn derived_a_program_that_watches_gets_the_alarm() {
    let node = SampleNode::of_the_sample();
    let network = network_called("regtest").unwrap();
    watch(&node.blocks(), network, &node.own(), None, Looks::Once).unwrap();

    let node = SampleNode::new();
    let mut followed = blocks()[..=121].to_vec();
    followed.push(too_rich(&blocks()[122]));
    followed.push(empty_block_after(&followed[122], 123, 1));
    node.receive(&followed);
    let alarm = watch(&node.blocks(), network, &node.own(), None, Looks::ForEver).unwrap_err();
    assert!(alarm.to_string().starts_with("block 122 REFUSED: bad-cb-amount: "), "{alarm}");
}

/// Two blocks come together, on a branch whose first one is bad. The node takes neither: nobody has to be woken up. Then a node with a fault
/// takes them, and writes the coins of the second one in its files.
#[test]
fn neutral_a_branch_that_the_node_refused_too_is_no_alarm() {
    let (node, refused) = (SampleNode::new(), Refused::branch_of_two());
    node.receive(&refused.taken);
    node.receive_records_without_coins(&refused.taken[1..]);
    let mut ledger = ledger(&node);
    assert_eq!(look(&mut ledger).unwrap(), ["valid up to block 101, 101 new, 101 coins"]);

    node.receive(&refused.blocks());
    let [line] = look(&mut ledger).unwrap().try_into().unwrap();
    assert!(line.starts_with("block 101 REFUSED: bad-cb-amount: "), "{line}");
    assert!(line.ends_with(". The node did not go on after it"), "{line}");
    assert_eq!((look(&mut ledger).unwrap(), ledger.height()), (vec![], 101));

    node.receive_records_without_coins(&refused.blocks()[1..]);
    let alarm = look(&mut ledger).unwrap_err();
    let Alarm::Disagreement(words) = alarm else { panic!("{alarm:?}") };
    assert!(words.starts_with("block 101 REFUSED: bad-cb-amount: "), "{words}");
}

/// A node looks at a header before it writes a block: this one has already gone through its rules, or the disk changed it.
#[test]
fn breaking_a_header_that_no_node_would_write_is_an_alarm_at_once() {
    let node = SampleNode::new();
    let mut taken = blocks();
    taken[122] = mined_again(&taken[122], |block| block.header.time = 1_300_000_000);
    node.receive(&taken);
    let alarm = look(&mut ledger(&node)).unwrap_err();
    let Alarm::Disagreement(words) = alarm else { panic!("{alarm:?}") };
    assert!(words.starts_with("block 122 REFUSED: time-too-old: "), "{words}");
}

#[test]
fn breaking_a_file_cut_in_the_middle_of_a_block_is_no_disagreement() {
    let node = SampleNode::new();
    node.receive(&blocks());
    let file = node.blocks().join("blk00000.dat");
    let bytes = std::fs::read(&file).unwrap();
    std::fs::write(&file, &bytes[..bytes.len() - 100]).unwrap();
    let mut ledger = ledger(&node);
    let alarm = look(&mut ledger).unwrap_err();
    assert!(matches!(alarm, Alarm::Unreadable(_)), "{alarm:?}");
    // The node has finished writing: nothing was lost.
    node.receive(&blocks());
    assert_eq!(look(&mut ledger).unwrap(), ["valid up to block 122, 122 new, 126 coins"]);
}

/// What the node answers each ten seconds, while our height stays the same.
fn standings(our_height: usize, answers: &[Result<usize, &str>]) -> Vec<Standing> {
    let mut left = answers.iter().map(|answer| answer.map_err(str::to_owned));
    let mut node = Node::new(|| left.next().unwrap());
    let start = Instant::now();
    let at = |look: usize| start + Duration::from_secs(10 * look as u64);
    (0..answers.len()).map(|look| node.compare(our_height, at(look)).unwrap()).collect()
}

#[test]
fn passing_a_node_that_takes_the_same_blocks_is_with_us() {
    assert_eq!(standings(122, &[Ok(122), Ok(123)]), [WithUs, Ahead]);
    // A block is in the files before the node has judged it.
    assert_eq!(standings(122, &[Ok(121), Ok(121), Ok(122)]), [Late, Late, WithUs]);
}

/// Its last block is good, and it does not want it: it goes on alone, or not at all.
#[test]
fn breaking_a_node_that_refuses_a_good_block_is_told_after_a_minute() {
    let found = standings(122, &[Ok(121); 8]);
    let stuck = || Stuck { height: 121 };
    assert_eq!(found, [Late, Late, Late, Late, Late, Late, stuck(), stuck()]);
    assert_eq!(
        refused_by_the_node(121, 122),
        "the node stays at block 121, and its files are valid up to block 122: it refuses block 122, or it is stuck"
    );
}

/// A file stops in the middle of the chain, or the folder is the one of another node: no block is judged any more, and it has to be said.
#[test]
fn breaking_a_node_far_ahead_of_its_files_is_told_after_a_minute() {
    let still = standings(62, &[Ok(122); 8]);
    let lost = |height| OutOfSight { height };
    assert_eq!(still, [Ahead, Ahead, Ahead, Ahead, Ahead, Ahead, lost(122), lost(122)]);
    // The node goes on, and we still see nothing of it.
    let climbing: Vec<_> = (122..130).map(Ok).collect();
    assert_eq!(standings(62, &climbing)[5..], [Ahead, lost(128), lost(129)]);
    assert_eq!(
        not_in_the_files(122, 62),
        "the node is at block 122, and nothing after block 62 is valid in these files: \
         it took a bad block, a file is damaged, or this is the folder of another node"
    );
}

/// We are the ones who read thousands of blocks, and a new one comes meanwhile, each time.
#[test]
fn neutral_a_node_ahead_while_we_read_its_blocks_makes_no_alarm() {
    let mut node = Node::new(|| Ok(1_000));
    let start = Instant::now();
    for look in 0..60_u64 {
        let our_height = usize::try_from(look).unwrap();
        let now = start + Duration::from_secs(40 * look);
        assert_eq!(node.compare(our_height, now), Some(Ahead));
    }
}

/// We were behind at the block 122, and now the node is: the minute begins again.
#[test]
fn neutral_the_minute_is_that_of_one_side_only() {
    let mut heights = [123, 123, 123, 122, 122].into_iter();
    let mut node = Node::new(|| Ok(heights.next().unwrap()));
    let start = Instant::now();
    let looks = [(122, 0), (122, 20), (122, 40), (123, 60), (123, 80)];
    let found = looks.map(|(our_height, second)| {
        node.compare(our_height, start + Duration::from_secs(second)).unwrap()
    });
    assert_eq!(found, [Ahead, Ahead, Ahead, Late, Late]);
}

/// The first time, a node has thousands of blocks in its files before it judges them. It is late for hours, and moves.
#[test]
fn neutral_a_node_that_catches_up_makes_no_alarm() {
    let climbing: Vec<_> = (0..60).map(Ok).collect();
    assert!(standings(5_000, &climbing).iter().all(|standing| *standing == Late));
}

/// A node that is stopped for an update has refused nothing.
#[test]
fn neutral_a_node_that_does_not_answer_is_no_disagreement() {
    let off = Silent("no answer".to_owned());
    let mut answers = vec![Ok(121)];
    answers.extend([Err("no answer"); 9]);
    // Back again, it needs a moment to judge the block that came meanwhile.
    answers.extend([Ok(121), Ok(122)]);
    let found = standings(122, &answers);
    assert_eq!(found[0], Late);
    assert!(found[1..10].iter().all(|standing| *standing == off));
    assert_eq!(found[10..], [Late, WithUs]);
}

/// Silent for ten minutes, it is no update any more: nobody knows whether it takes the good blocks. One answer, and the ten minutes begin again.
#[test]
fn breaking_a_node_silent_for_ten_minutes_is_told() {
    let looks = usize::try_from(LONGEST_SILENCE.as_secs() / 10).unwrap();
    let mut answers = vec![Err("no answer"); looks];
    answers.push(Ok(122));
    answers.extend(vec![Err("no answer"); looks + 1]);
    let found = standings(122, &answers);
    let (silent, lost) = (Silent("no answer".to_owned()), Lost("no answer".to_owned()));
    let (before, after) = found.split_at(looks);
    assert!(before.iter().all(|standing| *standing == silent));
    assert_eq!(after[0], WithUs);
    assert!(after[1..=looks].iter().all(|standing| *standing == silent));
    assert_eq!(after[looks + 1], lost);
    let words = "the node has not answered for 10 minutes: no answer";
    assert_eq!(silent_for_long("no answer"), words);
}

/// A node that is stuck lets its command wait: it is stopped, and the half of a number that it printed is no height.
#[test]
#[cfg(unix)]
fn breaking_a_command_that_does_not_end_is_no_answer() {
    let told = |script: &str| height_told_within(Duration::from_secs(1), &["sh", "-c", script]);
    let start = Instant::now();
    let no_answer = Err("sh gave no answer in 1 seconds".to_owned());
    assert_eq!(told("exec sleep 30"), no_answer);
    assert_eq!(told("printf 1; exec sleep 30"), no_answer);
    // It ends, and leaves a program behind it that holds its output.
    assert_eq!(told("printf 1; sleep 5 &"), no_answer);
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
#[cfg(unix)]
fn passing_a_command_that_takes_its_time_is_heard() {
    let told = |script: &str| height_told_within(Duration::from_secs(20), &["sh", "-c", script]);
    assert_eq!(told("sleep 0.3; echo 122"), Ok(122));
    // More words than a pipe holds do not stop it.
    assert_eq!(told("head -c 300000 /dev/zero >&2; echo 122"), Ok(122));
}

#[test]
fn derived_the_page_says_how_long_a_silence_may_be() {
    let page = include_str!("../README.md");
    assert_eq!(LONGEST_SILENCE, Duration::from_secs(600));
    assert!(page.contains("After ten minutes without an answer"));
}

#[test]
fn derived_the_node_is_not_asked_at_each_look() {
    let mut questions = 0;
    let mut node = Node::new(|| {
        questions += 1;
        Ok(122)
    });
    let start = Instant::now();
    let looks = (0..=20).map(|second| node.compare(122, start + Duration::from_secs(second)));
    assert_eq!(looks.flatten().count(), 3);
    assert_eq!(questions, 3);
}

#[test]
fn breaking_a_command_that_gives_no_height_is_named() {
    let error = height_told_by(&["a-command-that-nobody-has", "getblockcount"]).unwrap_err();
    assert!(error.starts_with("a-command-that-nobody-has: "), "{error}");
    let cargo = env!("CARGO");
    let error = height_told_by(&[cargo, "--version"]).unwrap_err();
    assert!(error.starts_with(&format!("{cargo} gave no height: cargo ")), "{error}");
}

/// Nothing on either output: the sentence does not stop at two dots.
#[test]
#[cfg(unix)]
fn breaking_a_command_that_says_nothing_is_told_so() {
    let error = height_told_by(&["true"]).unwrap_err();
    assert_eq!(error, "true gave no height, and said nothing");
}

/// Stopped and started again: it goes on from the last block, and not from the first.
#[test]
fn neutral_a_restart_changes_nothing() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=100]);
    look(&mut ledger(&node)).unwrap();
    node.receive(&blocks());
    let lines = look(&mut ledger(&node)).unwrap();
    assert_eq!(lines, ["valid up to block 122, 22 new, 126 coins"]);
}

/// A branch loses while the program is stopped: it goes back by itself, then forward.
#[test]
fn inverse_a_branch_that_lost_is_taken_back() {
    let node = SampleNode::new();
    let mut lost = blocks()[..=100].to_vec();
    lost.push(empty_block_after(&lost[100], 101, 7));
    node.receive(&lost);
    look(&mut ledger(&node)).unwrap();
    node.receive(&[lost.clone(), blocks()[101..].to_vec()].concat());
    node.receive_records_without_coins(&lost[1..]);
    let expected =
        ["another branch won: 1 block taken back", "valid up to block 122, 22 new, 126 coins"];
    assert_eq!(look(&mut ledger(&node)).unwrap(), expected);
}

#[test]
fn derived_the_files_are_read_again_only_when_they_change() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=100]);
    let mut files = WatchedFiles::new(&node.blocks());
    assert!(files.have_changed().unwrap());
    assert!(!files.have_changed().unwrap());
    node.receive(&blocks());
    assert!(files.have_changed().unwrap());
    assert!(!files.have_changed().unwrap());
}

/// A node keeps its file open for days, and writes a block at its end. Windows shows the old size of such a file in the list of its folder.
#[test]
fn passing_a_file_that_the_node_keeps_open_is_seen_to_grow() {
    use std::io::Write;
    let folder = std::env::temp_dir().join(format!("second-opinion-open-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut open = std::fs::File::create(folder.join("blk00000.dat")).unwrap();
    let mut files = WatchedFiles::new(&folder);
    assert!(files.have_changed().unwrap());
    open.write_all(b"a block").unwrap();
    assert!(files.have_changed().unwrap());
    assert!(!files.have_changed().unwrap());
    drop(open);
    std::fs::remove_dir_all(&folder).unwrap();
}
